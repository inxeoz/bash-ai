use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_bash-ai")
}

fn temp_prefix(tag: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("bash-ai-test-{}-{}-{}", tag, std::process::id(), id))
}

fn mock_openai(content: &'static str) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body = format!(
        "{{\"choices\":[{{\"message\":{{\"role\":\"assistant\",\"content\":{}}}}}]}}",
        serde_json::to_string(content).unwrap()
    );
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => break,
            };
            raw.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&raw);
            if let Some((head, body_str)) = text.split_once("\r\n\r\n") {
                if let Some(len) = head.lines().find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                }) {
                    if body_str.len() >= len {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(resp.as_bytes()).unwrap();
        String::from_utf8_lossy(&raw).into_owned()
    });
    (format!("http://{addr}/v1/chat/completions"), handle)
}

fn run_with(args: &[&str], url: &str, prefix: &PathBuf) -> Output {
    Command::new(bin())
        .args(args)
        .env("BASH_AI_PROVIDER", "openai")
        .env("BASH_AI_OPENAI_URL", url)
        .env("BASH_AI_OPENAI_API_KEY", "test-key")
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .env("BASH_AI_BRIEF_FILE", prefix.with_extension("brief.md"))
        .env("BASH_AI_CONVERSATION_FILE", prefix.with_extension("conversation.log"))
        .env("BASH_AI_HINTS", "off")
        .output()
        .unwrap()
}

#[test]
fn version_and_status() {
    let out = Command::new(bin()).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "bash-ai 0.6.0");

    let out = Command::new(bin())
        .args(["--mode", "status", "--format", "json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert!(v["output"].as_str().unwrap().contains("provider:"));
}

#[test]
fn command_mode_json_risk_stage_and_pop() {
    let (url, server) = mock_openai("rm -rf /");
    let prefix = temp_prefix("cmd");
    let out = run_with(
        &["--mode", "command", "--shell", "nushell", "--format", "json", "--stage", "erase everything"],
        &url,
        &prefix,
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let req = server.join().unwrap();
    assert!(req.contains("nushell command generator"), "request was: {req}");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["output"], "rm -rf /");
    assert_eq!(v["risky"], true);
    assert!(v["risk_reason"].as_str().is_some());
    assert!(v["staged"].as_str().is_some());

    let popped = run_with(&["--mode", "pop", "--format", "json"], &url, &prefix);
    let p: serde_json::Value = serde_json::from_slice(&popped.stdout).unwrap();
    assert_eq!(p["output"], "rm -rf /");
    let _ = std::fs::remove_file(prefix.with_extension("pending"));
}

#[test]
fn command_mode_plain_safe() {
    let (url, _server) = mock_openai("find . -name '*.txt'\n");
    let prefix = temp_prefix("safe");
    let out = run_with(&["show text files"], &url, &prefix);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "find . -name '*.txt'");
}

#[test]
fn coach_explain_and_debrief() {
    let (url1, _s1) = mock_openai("Line one.\nLine two.\nLine three.");
    let (url2, _s2) = mock_openai("Depth 1 note.");
    let (url3, _s3) = mock_openai("Cause: missing dir\nFIX: mkdir -p out");
    let prefix = temp_prefix("teach");

    let coach = run_with(&["--mode", "coach", "--input", "ls /tmp", "--format", "json"], &url1, &prefix);
    assert!(coach.status.success());
    let v: serde_json::Value = serde_json::from_slice(&coach.stdout).unwrap();
    assert!(v["output"].as_str().unwrap().starts_with("bash-ai: Line one."));

    let explain = run_with(&["--mode", "explain", "--input", "ls /tmp", "--format", "json"], &url2, &prefix);
    assert!(explain.status.success());

    let debrief = run_with(
        &["--mode", "debrief", "--last-command", "ls /missing", "--exit-code", "2", "--format", "json", "--stage"],
        &url3,
        &prefix,
    );
    assert!(debrief.status.success(), "{}", String::from_utf8_lossy(&debrief.stderr));
    let d: serde_json::Value = serde_json::from_slice(&debrief.stdout).unwrap();
    assert_eq!(d["fix"], "mkdir -p out");
    assert_eq!(d["staged"].is_null(), false);
}

#[test]
fn brief_note_and_forget() {
    let prefix = temp_prefix("brief");
    let out = run_with(&["note", "this project uses make test"], "http://127.0.0.1:1", &prefix);
    assert!(out.status.success());
    let out = run_with(&["brief"], "http://127.0.0.1:1", &prefix);
    assert!(String::from_utf8_lossy(&out.stdout).contains("this project uses make test"));
    let out = run_with(&["forget"], "http://127.0.0.1:1", &prefix);
    assert!(String::from_utf8_lossy(&out.stdout).contains("brief cleared"));
}

#[test]
fn answer_mode_appends_conversation() {
    let (url, _server) = mock_openai("Use ```bash\necho hi\n```");
    let prefix = temp_prefix("answer");
    let out = run_with(
        &["--mode", "answer", "--no-search", "--format", "json", "how to print hi"],
        &url,
        &prefix,
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let conv = std::fs::read_to_string(prefix.with_extension("conversation.log")).unwrap();
    assert!(conv.contains("User: how to print hi"));
}

#[test]
fn custom_provider_command() {
    let prefix = temp_prefix("custom");
    let out = Command::new(bin())
        .args(["--mode", "command", "--format", "json", "list files"])
        .env("BASH_AI_PROVIDER", "custom")
        .env("BASH_AI_CUSTOM_COMMAND", "cat")
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert!(v["output"].as_str().unwrap().contains("list files"));
}

#[test]
fn invalid_provider_reports_json_error() {
    let out = Command::new(bin())
        .args(["--mode", "command", "--format", "json", "list files"])
        .env("BASH_AI_PROVIDER", "nonexistent")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
}
