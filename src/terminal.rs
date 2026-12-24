use crate::config::Config;
use crate::redact::redact;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Maximum size of a single terminal log file: 10 MB.
pub const TERMINAL_LOG_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// One finished command recorded by the shell hook.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandRecord {
    pub id: u64,
    pub command: String,
    pub command_name: String,
    pub exit_code: i32,
    pub cwd: String,
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    pub interactive: bool,
    pub started_at: String,
}

/// Truncate to at most `max` bytes without cutting a UTF-8 character.
pub fn truncate_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn utc_now() -> String {
    std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn sanitize(record: &CommandRecord, output_max: usize) -> CommandRecord {
    let started_at = if record.started_at.trim().is_empty() {
        utc_now()
    } else {
        record.started_at.clone()
    };
    CommandRecord {
        id: record.id,
        command: redact(&record.command),
        command_name: redact(&record.command_name),
        exit_code: record.exit_code,
        cwd: redact(&record.cwd),
        stdout: if record.interactive {
            None
        } else {
            record.stdout.as_deref().map(|s| truncate_bytes(&redact(s), output_max))
        },
        stderr: if record.interactive {
            None
        } else {
            record.stderr.as_deref().map(|s| truncate_bytes(&redact(s), output_max))
        },
        interactive: record.interactive,
        started_at,
    }
}

fn read_lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.to_string())
        .collect()
}

/// Append one sanitized record and enforce the 10 MB log cap by dropping oldest lines.
pub fn append(config: &Config, record: &CommandRecord) -> Result<()> {
    let path = &config.terminal_log;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut lines = read_lines(path);
    let mut max_id = 0u64;
    for line in &lines {
        if let Ok(r) = serde_json::from_str::<CommandRecord>(line) {
            max_id = max_id.max(r.id);
        }
    }
    let mut entry = record.clone();
    if entry.id == 0 {
        entry.id = max_id + 1;
    }
    let entry = sanitize(&entry, config.terminal_output_max);
    lines.push(serde_json::to_string(&entry)?);

    let mut total: u64 = lines.iter().map(|l| l.len() as u64 + 1).sum();
    while total > TERMINAL_LOG_MAX_BYTES && lines.len() > 1 {
        let removed = lines.remove(0);
        total = total.saturating_sub(removed.len() as u64 + 1);
    }

    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, lines.join("\n") + "\n")?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Load all valid records from the terminal log, oldest first.
pub fn load(config: &Config) -> Vec<CommandRecord> {
    read_lines(&config.terminal_log)
        .iter()
        .filter_map(|line| serde_json::from_str::<CommandRecord>(line).ok())
        .collect()
}

/// Short context summary of the most recent commands for the assistant prompt.
pub fn context(config: &Config) -> Option<String> {
    let records = load(config);
    if records.is_empty() {
        return None;
    }
    let take = config.terminal_context_commands.max(1);
    let recent = &records[records.len().saturating_sub(take)..];
    let mut out = String::from("Recent terminal commands:\n");
    let per_cmd = config.terminal_output_max.min(512);
    for r in recent {
        out.push_str(&format!(
            "#{} {} | exit={} | cwd={}",
            r.id, r.command, r.exit_code, r.cwd
        ));
        if r.interactive {
            out.push_str(" | interactive (no captured output)");
        }
        out.push('\n');
        if !r.interactive {
            if let Some(stdout) = &r.stdout {
                let tail = stdout.trim();
                if !tail.is_empty() {
                    out.push_str(&format!("  stdout: {}\n", truncate_bytes(tail, per_cmd)));
                }
            }
            if let Some(stderr) = &r.stderr {
                let tail = stderr.trim();
                if !tail.is_empty() {
                    out.push_str(&format!("  stderr: {}\n", truncate_bytes(tail, per_cmd)));
                }
            }
        }
    }
    Some(redact(out.trim_end()))
}

/// Select up to `limit` most recent records and return the count left out.
pub fn select(records: &[CommandRecord], limit: usize) -> (&[CommandRecord], usize) {
    let take = limit.min(records.len());
    let start = records.len() - take;
    (&records[start..], start)
}

fn fit_cell(text: &str, width: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = flat.chars().collect();
    if chars.len() <= width {
        let mut out: String = chars.into_iter().collect();
        out.push_str(&" ".repeat(width - out.chars().count()));
        return out;
    }
    let keep = width.saturating_sub(3);
    let mut out: String = chars[..keep].into_iter().collect();
    out.push_str("...");
    out
}

/// Render terminal records as a compact table with `...` for long values.
pub fn format_table(records: &[CommandRecord]) -> String {
    const COLS: [(&str, usize); 9] = [
        ("ID", 5),
        ("EXIT", 5),
        ("PROGRAM", 12),
        ("COMMAND", 40),
        ("CWD", 22),
        ("STDOUT", 16),
        ("STDERR", 16),
        ("TTY", 3),
        ("STARTED", 20),
    ];
    if records.is_empty() {
        return "No terminal records found.".to_string();
    }
    let header = COLS
        .iter()
        .map(|(name, width)| fit_cell(name, *width))
        .collect::<Vec<_>>()
        .join(" | ");
    let sep = COLS
        .iter()
        .map(|(_, width)| "-".repeat(*width))
        .collect::<Vec<_>>()
        .join("-+-");
    let mut out = format!("{header}\n{sep}");
    for r in records {
        let stdout = r.stdout.as_deref().unwrap_or("-");
        let stderr = r.stderr.as_deref().unwrap_or("-");
        let cols = [
            fit_cell(&r.id.to_string(), 5),
            fit_cell(&r.exit_code.to_string(), 5),
            fit_cell(&r.command_name, 12),
            fit_cell(&r.command, 40),
            fit_cell(&r.cwd, 22),
            fit_cell(stdout, 16),
            fit_cell(stderr, 16),
            fit_cell(if r.interactive { "yes" } else { "no" }, 3),
            fit_cell(&r.started_at, 20),
        ];
        out.push_str(&format!("\n{}", cols.join(" | ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn test_config(tag: &str) -> Config {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut config = Config::load();
        config.terminal_log = std::env::temp_dir().join(format!(
            "bash-ai-terminal-{}-{}-{}.jsonl",
            tag,
            std::process::id(),
            id
        ));
        let _ = std::fs::remove_file(&config.terminal_log);
        config
    }

    fn record(cmd: &str, stdout: Option<&str>, stderr: Option<&str>, interactive: bool) -> CommandRecord {
        CommandRecord {
            id: 0,
            command: cmd.to_string(),
            command_name: cmd.split_whitespace().next().unwrap_or("").to_string(),
            exit_code: 101,
            cwd: "/home/you/project".to_string(),
            stdout: stdout.map(|s| s.to_string()),
            stderr: stderr.map(|s| s.to_string()),
            interactive,
            started_at: "2026-12-23T10:00:00Z".to_string(),
        }
    }

    #[test]
    fn parses_json_line_and_interactive_nulls() {
        let line = r#"{"id":178,"command":"cargo test","command_name":"cargo","exit_code":101,"cwd":"/home/you/project","stdout":"...","stderr":"","interactive":false,"started_at":"2026-12-23T10:00:00Z"}"#;
        let r: CommandRecord = serde_json::from_str(line).unwrap();
        assert_eq!(r.id, 178);
        assert_eq!(r.command_name, "cargo");
        assert_eq!(r.exit_code, 101);

        let interactive = r#"{"id":179,"command":"less README.md","command_name":"less","exit_code":0,"cwd":"/tmp","stdout":null,"stderr":null,"interactive":true,"started_at":"2026-12-23T10:01:00Z"}"#;
        let r: CommandRecord = serde_json::from_str(interactive).unwrap();
        assert!(r.interactive);
        assert!(r.stdout.is_none());
        assert!(r.stderr.is_none());
    }

    #[test]
    fn append_redacts_truncates_and_assigns_ids() {
        let mut config = test_config("append");
        config.terminal_output_max = 16;
        let secret = "GROQ_API_KEY=gsk_secret123456 Bearer abc.def-123";
        append(&config, &record(secret, Some(secret), Some("failed line"), false)).unwrap();
        append(&config, &record("less README.md", Some("should vanish"), Some("x"), true)).unwrap();
        let records = load(&config);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].id, 1);
        assert_eq!(records[1].id, 2);
        assert!(!records[0].command.contains("gsk_secret123456"));
        assert!(!records[0].stdout.as_deref().unwrap().contains("abc.def-123"));
        assert!(records[0].stdout.as_deref().unwrap().len() <= 16);
        assert!(records[1].stdout.is_none());
        assert!(records[1].stderr.is_none());
        let _ = std::fs::remove_file(&config.terminal_log);
    }

    #[test]
    fn context_keeps_recent_commands_and_redacts() {
        let mut config = test_config("context");
        config.terminal_context_commands = 2;
        for i in 0..4 {
            append(&config, &record(&format!("echo {i}"), Some(&format!("out {i}")), None, false)).unwrap();
        }
        let ctx = context(&config).unwrap();
        assert_eq!(ctx.matches("#").count(), 2); // two headers, no # in commands
        assert!(ctx.contains("echo 2"));
        assert!(ctx.contains("echo 3"));
        assert!(!ctx.contains("echo 0"));
        let _ = std::fs::remove_file(&config.terminal_log);
    }

    #[test]
    fn caps_log_at_ten_megabytes() {
        let mut config = test_config("cap");
        config.terminal_output_max = 512 * 1024;
        let big = "x".repeat(512 * 1024);
        for _ in 0..21 {
            append(&config, &record("echo big", Some(&big), None, false)).unwrap();
        }
        let meta = std::fs::metadata(&config.terminal_log).unwrap();
        assert!(meta.len() <= TERMINAL_LOG_MAX_BYTES);
        let records = load(&config);
        assert!(records.len() < 21);
        assert_eq!(records.last().unwrap().id, 21);
        let _ = std::fs::remove_file(&config.terminal_log);
    }


    #[test]
    fn table_renders_and_truncates() {
        let config = test_config("table");
        append(&config, &record("less README.md", None, None, true)).unwrap();
        append(
            &config,
            &record("echo this is a very long command line that must be cut", Some("some output"), None, false),
        )
        .unwrap();
        let records = load(&config);
        let (shown, hidden) = select(&records, 1);
        assert_eq!(hidden, 1);
        let table = format_table(shown);
        assert!(table.contains("ID"));
        assert!(table.contains("EXIT"));
        assert!(table.contains("..."));
        assert!(!table.contains("must be cut"));
        let (shown, hidden) = select(&records, 10);
        assert_eq!(hidden, 0);
        let all = format_table(shown);
        assert!(all.contains(" | yes | "));
        assert_eq!(all.lines().count(), 4);
        let _ = std::fs::remove_file(&config.terminal_log);
    }
    #[test]
    fn truncate_bytes_respects_utf8() {
        assert_eq!(truncate_bytes("ééé", 3), "é");
        assert_eq!(truncate_bytes("abc", 10), "abc");
    }
}
