use crate::cli::Shell;
use crate::config::Config;
use crate::redact::redact;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct DocsCache {
    pub key: String,
    pub value: String,
}

fn program(cmd: &str) -> Option<String> {
    let mut expect_arg = false;
    for word in cmd.split_whitespace() {
        if expect_arg {
            expect_arg = false;
            continue;
        }
        match word {
            "sudo" | "command" | "builtin" | "env" | "time" => continue,
            "-u" | "-C" => {
                expect_arg = true;
                continue;
            }
            w if w.starts_with('-') || w.contains('=') => continue,
            w => {
                let re = regex::Regex::new(r"^[A-Za-z0-9_./][A-Za-z0-9_./+-]*$").unwrap();
                if re.is_match(w) {
                    return Some(w.rsplit('/').next().unwrap_or(w).to_string());
                }
                return None;
            }
        }
    }
    None
}

fn run_bounded(args: &[&str], seconds: u64, cap: usize, env: &[(&str, &str)]) -> Option<String> {
    let mut cmd = Command::new(args[0]);
    cmd.args(&args[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let mut bytes = out.stdout;
    if bytes.len() < 20 {
        bytes = out.stderr;
    }
    if bytes.len() < 20 {
        return None;
    }
    bytes.truncate(cap.min(bytes.len()));
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn local_docs_into(config: &Config, shell: Shell, cmd: &str, cache: &mut DocsCache) {
    if !config.local_docs {
        cache.value.clear();
        return;
    }
    let Some(prog) = program(cmd) else {
        return;
    };
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let key = format!("{cwd}|{}|{prog}", shell.label());
    if cache.key == key {
        return;
    }

    let mut out = String::new();
    if shell == Shell::Nushell {
        let nu_cmd = format!("help '{prog}'");
        if let Some(help) = run_bounded(&["nu", "-c", &nu_cmd], 3, 2048, &[]) {
            if !help.starts_with("Error:") && help.len() >= 20 {
                out = format!("Local docs (nu help {prog}):\n{help}");
            }
        }
    }
    if out.is_empty() {
        if let Some(help) = run_bounded(&[&prog, "--help"], 3, 2048, &[]) {
            if help.len() >= 20 {
                out = format!("Local docs ({prog} --help):\n{help}");
            }
        }
    }
    if out.is_empty() {
        let has_col = find_in_path("col");
        let text = if has_col {
            run_bounded(&["sh", "-c", &format!("MANWIDTH=80 man '{prog}' 2>/dev/null | col -b")], 3, 1536, &[])
        } else {
            run_bounded(&["sh", "-c", &format!("MANWIDTH=80 man '{prog}' 2>/dev/null")], 3, 1536, &[])
        };
        if let Some(t) = text {
            if t.len() >= 20 {
                out = format!("Local docs (man {prog}):\n{t}");
            }
        }
    }
    for file in ["README.md", "Makefile", "package.json"] {
        if let Ok(mut f) = std::fs::File::open(file) {
            let mut buf = [0u8; 512];
            let n = f.read(&mut buf).unwrap_or(0);
            if n > 0 {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&format!("{file}:\n{}", String::from_utf8_lossy(&buf[..n])));
            }
        }
    }
    if out.len() > config.local_docs_max {
        out.truncate(config.local_docs_max);
    }
    cache.value = redact(&out);
    cache.key = key;
}

fn find_in_path(prog: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|d| d.join(prog).is_file())
}
