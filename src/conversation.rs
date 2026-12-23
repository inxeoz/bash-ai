use crate::config::Config;
use anyhow::Result;

const SEP: &str = "\n==== bash-ai turn ====\n";

fn turns(text: &str, limit: usize) -> Vec<String> {
    let mut parts: Vec<String> = text.split(SEP).map(|s| s.to_string()).collect();
    if parts.last().map(|s| s.is_empty()).unwrap_or(false) {
        parts.pop();
    }
    if parts.len() > limit {
        parts = parts[parts.len() - limit..].to_vec();
    }
    parts
}

pub fn append(config: &Config, q: &str, a: &str) -> Result<()> {
    if config.conversation_turns == 0 {
        return Ok(());
    }
    if let Some(parent) = config.conversation_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(&config.conversation_file).unwrap_or_default();
    let mut list = turns(&existing, config.conversation_turns.saturating_sub(1));
    list.push(format!("User: {q}\nAssistant: {a}"));
    let mut body = list.join(SEP);
    body.push_str(SEP);
    std::fs::write(&config.conversation_file, body)?;
    Ok(())
}

pub fn context(config: &Config) -> Option<String> {
    if config.conversation_turns == 0 {
        return None;
    }
    let text = std::fs::read_to_string(&config.conversation_file).ok()?;
    let list = turns(&text, config.conversation_turns);
    if list.is_empty() {
        return None;
    }
    Some(format!("Previous conversation:\n\n{}\n", list.join(SEP)))
}

pub fn last_question(config: &Config) -> Option<String> {
    let text = std::fs::read_to_string(&config.conversation_file).ok()?;
    text.lines()
        .rev()
        .find_map(|line| line.strip_prefix("User: "))
        .map(|s| s.to_string())
}

pub fn reset(config: &Config) -> Result<String> {
    if config.conversation_file.exists() {
        std::fs::remove_file(&config.conversation_file)?;
    }
    Ok("bash-ai: conversation cleared".to_string())
}
