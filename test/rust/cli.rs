use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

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
fn default_hints_are_off() {
    let out = Command::new(bin())
        .args(["--mode", "status"])
        .env_remove("BASH_AI_HINTS")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("hints: off"), "status was: {text}");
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

fn read_request(stream: &mut std::net::TcpStream) -> String {
    stream.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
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
    String::from_utf8_lossy(&raw).into_owned()
}

fn write_response(stream: &mut std::net::TcpStream, body: &str) {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn mock_scripted(responses: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let mut received = Vec::new();
        for body in responses {
            if let Ok((mut stream, _)) = listener.accept() {
                received.push(read_request(&mut stream));
                write_response(&mut stream, &body);
            }
        }
        received
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn assistant_tool_loop_stages_and_flags_risk() {
    let first = r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"call_1","type":"function","function":{"name":"list_commands","arguments":"{\"limit\":3}"}}]}}]}"#.to_string();
    let second = r#"{"choices":[{"message":{"role":"assistant","content":"You asked to erase everything:\n\n```bash\nrm -rf /\n```"}}]}"#.to_string();
    let (url, server) = mock_scripted(vec![first, second]);
    let prefix = temp_prefix("assistant");
    let log = prefix.with_extension("jsonl");
    std::fs::write(
        &log,
        r#"{"id":1,"command":"echo GROQ_API_KEY=gsk_secret123456","command_name":"echo","exit_code":0,"cwd":"/tmp","stdout":"GROQ_API_KEY=gsk_secret123456","stderr":null,"interactive":false,"started_at":"2026-12-23T10:00:00Z"}"#,
    )
    .unwrap();

    let out = Command::new(bin())
        .args(["--mode", "assistant", "--format", "json", "--stage", "--input", "erase everything"])
        .env("BASH_AI_PROVIDER", "openai")
        .env("BASH_AI_OPENAI_URL", &url)
        .env("BASH_AI_OPENAI_API_KEY", "test-key")
        .env("BASH_AI_TERMINAL_LOG", &log)
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .env("BASH_AI_BRIEF_FILE", prefix.with_extension("brief.md"))
        .env("BASH_AI_MARKDOWN_RENDERER", "off")
        .env("BASH_AI_SEARCH_BACKEND", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert!(v["output"].as_str().unwrap().contains("rm -rf /"));
    assert!(v["rendered"].as_str().unwrap().contains("rm -rf /"));
    assert_eq!(v["risky"], true);
    assert_eq!(v["risk_reason"], "recursive delete of root");
    assert!(v["warning"].is_null());
    assert_eq!(
        std::fs::read_to_string(prefix.with_extension("pending")).unwrap().trim(),
        "rm -rf /"
    );

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("\"tools\""));
    assert!(requests[0].contains("list_commands"));
    assert!(!requests[0].contains("\"name\":\"web_search\""));
    assert!(requests[1].contains("\"tool_call_id\":\"call_1\""));
    assert!(!requests[1].contains("gsk_secret123456"));
    assert!(requests[1].contains("***REDACTED***"));
    let _ = std::fs::remove_file(&log);
    let _ = std::fs::remove_file(prefix.with_extension("pending"));
}

#[test]
fn assistant_stops_at_max_seconds_ceiling() {
    let first = r#"{"choices":[{"message":{"role":"assistant","content":"Looking into it","tool_calls":[{"id":"call_1","type":"function","function":{"name":"list_files","arguments":"{}"}}]}}]}"#.to_string();
    let (url, _server) = mock_scripted(vec![first]);
    let prefix = temp_prefix("ceiling");
    let start = Instant::now();
    let out = Command::new(bin())
        .args(["--mode", "assistant", "--format", "json", "--stage", "--input", "what changed"])
        .env("BASH_AI_PROVIDER", "openai")
        .env("BASH_AI_OPENAI_URL", &url)
        .env("BASH_AI_OPENAI_API_KEY", "test-key")
        .env("BASH_AI_ASSISTANT_MAX_SECONDS", "1")
        .env("BASH_AI_TERMINAL_LOG", prefix.with_extension("jsonl"))
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .env("BASH_AI_MARKDOWN_RENDERER", "off")
        .env("BASH_AI_SEARCH_BACKEND", "off")
        .output()
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(4), "ceiling not enforced");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert!(v["warning"].as_str().unwrap().contains("stopped after 1s"));
    assert!(!prefix.with_extension("pending").exists());
}

#[test]
fn pop_includes_risk_fields() {
    let prefix = temp_prefix("pop-risk");
    std::fs::write(prefix.with_extension("pending"), "git push --force\n").unwrap();
    let out = Command::new(bin())
        .args(["--mode", "pop", "--format", "json"])
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["output"], "git push --force");
    assert_eq!(v["risky"], true);
    assert_eq!(v["risk_reason"], "forced git push");
}

#[test]
fn terminal_record_mode_redacts_and_writes() {
    let prefix = temp_prefix("term-record");
    let line = r#"{"id":0,"command":"echo GROQ_API_KEY=gsk_secret123456","command_name":"echo","exit_code":0,"cwd":"/tmp","stdout":"Bearer abc.def-123","stderr":null,"interactive":false,"started_at":"2026-12-23T10:00:00Z"}"#;
    let out = Command::new(bin())
        .args(["--mode", "terminal-record", "--input", "-"])
        .env("BASH_AI_TERMINAL_LOG", prefix.with_extension("jsonl"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(line.as_bytes())?;
            child.wait_with_output()
        })
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let log = std::fs::read_to_string(prefix.with_extension("jsonl")).unwrap();
    assert!(log.contains("\"id\":1"));
    assert!(!log.contains("gsk_secret123456"));
    assert!(!log.contains("abc.def-123"));
    assert!(log.contains("***REDACTED***"));
    let _ = std::fs::remove_file(prefix.with_extension("jsonl"));
}

#[test]
fn assistant_tool_loop_anthropic_gemini_and_ollama() {
    // Anthropic
    let a1 = r#"{"content":[{"type":"tool_use","id":"t1","name":"list_files","input":{}}]}"#.to_string();
    let a2 = r#"{"content":[{"type":"text","text":"Try:\n```bash\necho anthropic\n```"}]}"#.to_string();
    let (url, server) = mock_scripted(vec![a1, a2]);
    let prefix = temp_prefix("anthropic-tools");
    let out = Command::new(bin())
        .args(["--mode", "assistant", "--format", "json", "--stage", "--input", "list"])
        .env("BASH_AI_PROVIDER", "anthropic")
        .env("BASH_AI_ANTHROPIC_URL", &url)
        .env("ANTHROPIC_API_KEY", "test-key")
        .env("BASH_AI_TERMINAL_LOG", prefix.with_extension("jsonl"))
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .env("BASH_AI_MARKDOWN_RENDERER", "off")
        .env("BASH_AI_SEARCH_BACKEND", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(prefix.with_extension("pending")).unwrap().trim(),
        "echo anthropic"
    );
    let reqs = server.join().unwrap();
    assert!(reqs[0].contains("\"input_schema\""));
    assert!(reqs[1].contains("\"tool_use_id\":\"t1\""));
    let _ = std::fs::remove_file(prefix.with_extension("pending"));

    // Gemini
    let g1 = r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"list_files","args":{}}}]}}]}"#.to_string();
    let g2 = r#"{"candidates":[{"content":{"parts":[{"text":"Try:\n```bash\necho gemini\n```"}]}}]}"#.to_string();
    let (url, server) = mock_scripted(vec![g1, g2]);
    let prefix = temp_prefix("gemini-tools");
    let out = Command::new(bin())
        .args(["--mode", "assistant", "--format", "json", "--stage", "--input", "list"])
        .env("BASH_AI_PROVIDER", "gemini")
        .env("BASH_AI_GEMINI_URL", &url)
        .env("GEMINI_API_KEY", "test-key")
        .env("BASH_AI_TERMINAL_LOG", prefix.with_extension("jsonl"))
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .env("BASH_AI_MARKDOWN_RENDERER", "off")
        .env("BASH_AI_SEARCH_BACKEND", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(prefix.with_extension("pending")).unwrap().trim(),
        "echo gemini"
    );
    let reqs = server.join().unwrap();
    assert!(reqs[0].contains("functionDeclarations"));
    assert!(reqs[1].contains("functionResponse"));
    let _ = std::fs::remove_file(prefix.with_extension("pending"));

    // Ollama must use /api/chat in assistant mode
    let o1 = r#"{"message":{"content":"checking","tool_calls":[{"function":{"name":"list_files","arguments":{}}}]}}"#.to_string();
    let o2 = r#"{"message":{"content":"Try:\n```bash\necho ollama\n```"}}"#.to_string();
    let (url, server) = mock_scripted(vec![o1, o2]);
    let prefix = temp_prefix("ollama-tools");
    let out = Command::new(bin())
        .args(["--mode", "assistant", "--format", "json", "--stage", "--input", "list"])
        .env("BASH_AI_PROVIDER", "ollama")
        .env("BASH_AI_OLLAMA_URL", &url)
        .env("BASH_AI_TERMINAL_LOG", prefix.with_extension("jsonl"))
        .env("BASH_AI_PENDING_FILE", prefix.with_extension("pending"))
        .env("BASH_AI_MARKDOWN_RENDERER", "off")
        .env("BASH_AI_SEARCH_BACKEND", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(prefix.with_extension("pending")).unwrap().trim(),
        "echo ollama"
    );
    let reqs = server.join().unwrap();
    assert!(reqs[0].contains("POST /api/chat"));
    assert!(reqs[0].contains("\"tools\""));
    assert!(reqs[1].contains("\"role\":\"tool\""));
    let _ = std::fs::remove_file(prefix.with_extension("pending"));
}

#[test]
fn show_current_terminal_structure_table_and_json() {
    let prefix = temp_prefix("table");
    let log = prefix.with_extension("jsonl");
    let mut lines = Vec::new();
    for i in 1..=4 {
        lines.push(format!(
            r#"{{"id":{i},"command":"echo command number {i}","command_name":"echo","exit_code":0,"cwd":"/tmp/work","stdout":"out {i}","stderr":null,"interactive":false,"started_at":"2026-12-24T10:00:0{i}Z"}}"#
        ));
    }
    std::fs::write(&log, lines.join("\n") + "\n").unwrap();

    let out = Command::new(bin())
        .args(["--show-current-terminal-structure", "--limit", "2"])
        .env("BASH_AI_TERMINAL_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("ID"));
    assert!(text.contains("EXIT"));
    assert!(text.contains("echo command number 3"));
    assert!(text.contains("echo command number 4"));
    assert!(!text.contains("echo command number 1"));
    assert!(text.contains("... (2 more records; use --limit 4)"));

    let out = Command::new(bin())
        .args(["--show-current-terminal-structre", "--limit", "0", "--format", "json"])
        .env("BASH_AI_TERMINAL_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["mode"], "terminal");
    let records = v["records"].as_array().unwrap();
    assert_eq!(records.len(), 4);
    assert_eq!(records[0]["id"], 1);
    assert_eq!(records[3]["command"], "echo command number 4");

    let _ = std::fs::remove_file(&log);
}

#[test]
fn show_command_prints_stdout_and_stderr() {
    let prefix = temp_prefix("show-command");
    let log = prefix.with_extension("jsonl");
    std::fs::write(
        &log,
        concat!(
            r#"{"id":1,"command":"cargo test","command_name":"cargo","exit_code":101,"cwd":"/tmp/project","stdout":"test result: FAILED","stderr":"assertion failed","interactive":false,"started_at":"2026-12-24T10:00:00Z"}"#,
            "\n",
            r#"{"id":2,"command":"less README.md","command_name":"less","exit_code":0,"cwd":"/tmp/project","stdout":null,"stderr":null,"interactive":true,"started_at":"2026-12-24T10:01:00Z"}"#,
            "\n",
        ),
    )
    .unwrap();

    let out = Command::new(bin())
        .args(["--show-command", "1"])
        .env("BASH_AI_TERMINAL_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("--- stdout ---\ntest result: FAILED"));
    assert!(text.contains("--- stderr ---\nassertion failed"));
    assert!(text.contains("exit_code: 101"));

    let out = Command::new(bin())
        .args(["--show-command", "2", "--format", "json"])
        .env("BASH_AI_TERMINAL_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["records"][0]["id"], 2);
    assert_eq!(v["records"][0]["interactive"], true);
    assert!(v["records"][0]["stdout"].is_null());
    assert!(String::from_utf8_lossy(&out.stdout).contains("(none)"));

    let out = Command::new(bin())
        .args(["--show-command", "99"])
        .env("BASH_AI_TERMINAL_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Command 99 not found."));
    let _ = std::fs::remove_file(&log);
}
