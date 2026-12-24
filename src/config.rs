use crate::registry::{self, ResolvedProvider};
use anyhow::{bail, Result};
use std::path::PathBuf;

pub struct Config {
    pub provider: String,
    pub pending_file: PathBuf,
    pub answer_max_tokens: usize,
    pub markdown_renderer: String,
    pub markdown_theme: String,
    pub search_backend: String,
    pub search_max_results: usize,
    pub conversation_turns: usize,
    pub conversation_file: PathBuf,
    pub hints: String,
    pub teach_level: u8,
    pub debrief_timeout: u64,
    pub local_docs: bool,
    pub brief_file: PathBuf,
    pub brief_max: usize,
    pub local_docs_max: usize,
    pub observe_output_max: usize,
    pub curl_max_time: u64,
    pub curl_retry: u32,
    pub prompt_extend: String,
    pub openai_thinking: String,
    pub openai_reasoning_effort: String,
    pub groq_reasoning_effort: String,
    pub custom_command: String,
    pub custom_url: String,
    pub custom_model: String,
    pub terminal_log: PathBuf,
    pub terminal_context_commands: usize,
    pub terminal_output_max: usize,
    pub assistant_key: String,
    pub assistant_max_seconds: u64,
    pub no_search: bool,
    pub depth_override: Option<u8>,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

pub fn config_home() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("bash-ai")
}

impl Config {
    pub fn load() -> Self {
        let raw_provider = env_or("BASH_AI_PROVIDER", "anthropic");
        let provider = match raw_provider.as_str() {
            "openai-compatible" | "openai_compatible" | "compatible" => "openai".to_string(),
            other => other.to_string(),
        };
        let home = config_home();
        Self {
            provider,
            pending_file: PathBuf::from(env_or(
                "BASH_AI_PENDING_FILE",
                "/tmp/bash-ai-pending",
            )),
            answer_max_tokens: env_usize("BASH_AI_ANSWER_MAX_TOKENS", 4096),
            markdown_renderer: env_or("BASH_AI_MARKDOWN_RENDERER", "auto"),
            markdown_theme: env_or("BASH_AI_MARKDOWN_THEME", "auto"),
            search_backend: env_or("BASH_AI_SEARCH_BACKEND", "auto"),
            search_max_results: env_usize("BASH_AI_SEARCH_MAX_RESULTS", 5),
            conversation_turns: env_usize("BASH_AI_CONVERSATION_TURNS", 6),
            conversation_file: PathBuf::from(env_or(
                "BASH_AI_CONVERSATION_FILE",
                &home.join("conversation.log").to_string_lossy(),
            )),
            hints: env_or("BASH_AI_HINTS", "errors"),
            teach_level: env_usize("BASH_AI_TEACH_LEVEL", 1).clamp(1, 3) as u8,
            debrief_timeout: env_u64("BASH_AI_DEBRIEF_TIMEOUT", 5),
            local_docs: env_or("BASH_AI_LOCAL_DOCS", "1") != "0",
            brief_file: PathBuf::from(env_or(
                "BASH_AI_BRIEF_FILE",
                &home.join("brief.md").to_string_lossy(),
            )),
            brief_max: env_usize("BASH_AI_BRIEF_MAX", 1024),
            local_docs_max: env_usize("BASH_AI_LOCAL_DOCS_MAX", 4096),
            observe_output_max: env_usize("BASH_AI_OBSERVE_OUTPUT_MAX", 2048),
            curl_max_time: env_u64("BASH_AI_CURL_MAX_TIME", 60),
            curl_retry: env_u64("BASH_AI_CURL_RETRY", 2) as u32,
            prompt_extend: env_or("BASH_AI_PROMPT_EXTEND", ""),
            openai_thinking: env_or("BASH_AI_OPENAI_THINKING", ""),
            openai_reasoning_effort: env_or("BASH_AI_OPENAI_REASONING_EFFORT", ""),
            groq_reasoning_effort: env_or("BASH_AI_GROQ_REASONING_EFFORT", ""),
            custom_command: env_or("BASH_AI_CUSTOM_COMMAND", ""),
            custom_url: env_or("BASH_AI_CUSTOM_URL", ""),
            custom_model: env_or("BASH_AI_CUSTOM_MODEL", ""),
            terminal_log: PathBuf::from(env_or(
                "BASH_AI_TERMINAL_LOG",
                &home.join("terminal.jsonl").to_string_lossy(),
            )),
            terminal_context_commands: env_usize("BASH_AI_TERMINAL_CONTEXT_COMMANDS", 8),
            terminal_output_max: env_usize("BASH_AI_TERMINAL_OUTPUT_MAX", 2048),
            assistant_key: env_or("BASH_AI_ASSISTANT_KEY", r"\C-k"),
            assistant_max_seconds: env_u64("BASH_AI_ASSISTANT_MAX_SECONDS", 10),
            no_search: false,
            depth_override: None,
        }
    }

    pub fn teach_level(&self) -> u8 {
        self.depth_override.unwrap_or(self.teach_level).clamp(1, 3)
    }

    pub fn validate(&self) -> Result<ResolvedProvider> {
        let resolved = ResolvedProvider::resolve(&self.provider, self)?;
        match self.provider.as_str() {
            "openai" => {
                if !self.openai_thinking.is_empty()
                    && self.openai_thinking != "0"
                    && self.openai_thinking != "1"
                {
                    bail!("BASH_AI_OPENAI_THINKING must be 0, 1, or unset.");
                }
            }
            "custom" => {
                if self.custom_command.is_empty() && self.custom_url.is_empty() {
                    bail!(
                        "Custom provider needs BASH_AI_CUSTOM_COMMAND or BASH_AI_CUSTOM_URL."
                    );
                }
            }
            _ => {}
        }
        Ok(resolved)
    }

    pub fn status_text(&self, config_err: Option<&str>) -> String {
        let mut out = String::from("bash-ai status\n");
        if let Some(err) = config_err {
            out.push_str(err);
            out.push('\n');
        }
        out.push_str(&format!("  provider: {}\n", self.provider));
        if let Some(spec) = registry::find(&self.provider) {
            out.push_str(&format!("  label: {}\n", spec.label));
        }
        if let Ok(resolved) = self.validate() {
            out.push_str(&format!("  model: {}\n", resolved.model));
            if !resolved.url.is_empty() {
                out.push_str(&format!("  url: {}\n", resolved.url));
            }
        } else if let Some(spec) = registry::find(&self.provider) {
            if !spec.model.is_empty() {
                out.push_str(&format!("  model: {}\n", spec.model));
            }
            if !spec.url.is_empty() {
                out.push_str(&format!("  url: {}\n", spec.url));
            }
        }
        let key_status = match self.provider.as_str() {
            "ollama" => "n/a (local)".to_string(),
            "custom" => "n/a (custom)".to_string(),
            _ => match self.validate() {
                Ok(r) if r.api_key.is_some() => "***set".to_string(),
                Ok(r) if r.key_mode == registry::KeyMode::Optional => "optional (unset)".to_string(),
                _ => "missing".to_string(),
            },
        };
        out.push_str(&format!("  api_key: {key_status}\n"));
        for tool in ["curl", "perl", "jq"] {
            let found = which(tool);
            out.push_str(&format!("  {tool}: {}\n", if found { "found" } else { "missing" }));
        }
        if self.pending_file.exists() && std::fs::metadata(&self.pending_file).map(|m| m.len() > 0).unwrap_or(false) {
            out.push_str(&format!("  pending: exists ({})\n", self.pending_file.display()));
        } else {
            out.push_str(&format!("  pending: none ({})\n", self.pending_file.display()));
        }
        if self.conversation_file.exists() && std::fs::metadata(&self.conversation_file).map(|m| m.len() > 0).unwrap_or(false) {
            let lines = std::fs::read_to_string(&self.conversation_file)
                .map(|s| s.lines().count())
                .unwrap_or(0);
            out.push_str(&format!(
                "  conversation: exists ({}, {lines} lines)\n",
                self.conversation_file.display()
            ));
        } else {
            out.push_str(&format!(
                "  conversation: none ({})\n",
                self.conversation_file.display()
            ));
        }
        if self.brief_file.exists() && std::fs::metadata(&self.brief_file).map(|m| m.len() > 0).unwrap_or(false) {
            let lines = std::fs::read_to_string(&self.brief_file)
                .map(|s| s.lines().count())
                .unwrap_or(0);
            out.push_str(&format!(
                "  brief: exists ({}, {lines} lines)\n",
                self.brief_file.display()
            ));
        } else {
            out.push_str(&format!("  brief: none ({})\n", self.brief_file.display()));
        }
        let hints = match self.hints.as_str() {
            "off" | "errors" | "ambient" => self.hints.as_str(),
            _ => "errors",
        };
        out.push_str(&format!("  hints: {hints}\n"));
        out.push_str(&format!("  teach depth: {}\n", self.teach_level()));
        out.push_str(&format!("  local docs: {}\n", if self.local_docs { 1 } else { 0 }));
        out.push_str(&format!("  assistant key: {}\n", self.assistant_key));
        out.push_str(&format!("  assistant max seconds: {}\n", self.assistant_max_seconds));
        out.push_str(&format!("  terminal log: {}\n", self.terminal_log.display()));
        out
    }
}

fn which(cmd: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        if dir.join(cmd).is_file() {
            return true;
        }
    }
    false
}
