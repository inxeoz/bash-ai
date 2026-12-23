use crate::config::Config;
use crate::redact::redact;
use anyhow::Result;

pub fn context(config: &Config) -> Option<String> {
    if config.brief_max == 0 {
        return None;
    }
    let bytes = std::fs::read(&config.brief_file).ok()?;
    let max = config.brief_max.min(bytes.len());
    if max == 0 {
        return None;
    }
    let head = String::from_utf8_lossy(&bytes[..max]);
    let body = redact(head.as_ref());
    if body.is_empty() {
        return None;
    }
    Some(format!("Session brief:\n{body}"))
}

pub fn append(config: &Config, text: &str) -> Result<String> {
    if text.trim().is_empty() {
        anyhow::bail!("Usage: bash-ai note \"text\"");
    }
    if let Some(parent) = config.brief_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let safe = redact(&text.replace('\n', " "));
    let safe = safe.trim_end();
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&config.brief_file)?;
    use std::io::Write;
    writeln!(f, "- {safe}")?;
    Ok("bash-ai: note saved".to_string())
}

pub fn show(config: &Config) -> String {
    match std::fs::read_to_string(&config.brief_file) {
        Ok(s) if !s.is_empty() => s.trim_end_matches('\n').to_string(),
        _ => "bash-ai: brief is empty (add notes with: bash-ai note \"text\")".to_string(),
    }
}

pub fn forget(config: &Config) -> Result<String> {
    if config.brief_file.exists() {
        std::fs::remove_file(&config.brief_file)?;
    }
    Ok("bash-ai: brief cleared".to_string())
}
