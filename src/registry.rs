use crate::config::Config;
use anyhow::{bail, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMode {
    Required,
    Optional,
    None,
}

#[derive(Clone, Copy, Debug)]
pub struct ProviderSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub model: &'static str,
    pub url: &'static str,
    pub key_envs: &'static [&'static str],
    pub key_mode: KeyMode,
}

use KeyMode::{None as NoKey, Optional, Required};

pub const PROVIDERS: &[ProviderSpec] = &[
    ProviderSpec {
        name: "anthropic",
        label: "Anthropic",
        model: "claude-haiku-4-5",
        url: "https://api.anthropic.com/v1/messages",
        key_envs: &["ANTHROPIC_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "ollama",
        label: "Ollama",
        model: "llama3.2",
        url: "http://localhost:11434",
        key_envs: &[],
        key_mode: NoKey,
    },
    ProviderSpec {
        name: "gemini",
        label: "Gemini",
        model: "gemini-2.5-flash",
        url: "https://generativelanguage.googleapis.com",
        key_envs: &["GEMINI_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "openai",
        label: "OpenAI",
        model: "gpt-5.4-mini",
        url: "https://api.openai.com/v1/chat/completions",
        key_envs: &["OPENAI_API_KEY", "BASH_AI_OPENAI_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "qwen",
        label: "Qwen",
        model: "qwen-flash",
        url: "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
        key_envs: &["QWEN_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "grok",
        label: "Grok",
        model: "grok-4.3",
        url: "https://api.x.ai/v1/chat/completions",
        key_envs: &["XAI_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "groq",
        label: "Groq",
        model: "openai/gpt-oss-20b",
        url: "https://api.groq.com/openai/v1/chat/completions",
        key_envs: &["GROQ_API_KEY", "BASH_AI_GROQ_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "mistral",
        label: "Mistral",
        model: "mistral-small-latest",
        url: "https://api.mistral.ai/v1/chat/completions",
        key_envs: &["MISTRAL_API_KEY"],
        key_mode: Required,
    },
    ProviderSpec {
        name: "custom",
        label: "Custom",
        model: "",
        url: "",
        key_envs: &[],
        key_mode: NoKey,
    },
];

pub const OPENAI_DEFAULT_URL: &str = "https://api.openai.com/v1/chat/completions";

pub fn find(name: &str) -> Option<&'static ProviderSpec> {
    PROVIDERS.iter().find(|p| p.name == name)
}

pub fn names() -> String {
    PROVIDERS
        .iter()
        .map(|p| p.name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Clone, Debug)]
pub struct ResolvedProvider {
    pub spec: &'static ProviderSpec,
    pub model: String,
    pub url: String,
    pub api_key: Option<String>,
    pub key_mode: KeyMode,
}

impl ResolvedProvider {
    pub fn resolve(name: &str, config: &Config) -> Result<Self> {
        let spec = find(name)
            .ok_or_else(|| anyhow::anyhow!("Invalid provider '{}'. Use one of: {}.", name, names()))?;

        let upper = name.to_ascii_uppercase();
        let model = std::env::var(format!("BASH_AI_{upper}_MODEL"))
            .unwrap_or_else(|_| spec.model.to_string());
        let mut url = std::env::var(format!("BASH_AI_{upper}_URL"))
            .unwrap_or_else(|_| spec.url.to_string());
        if name == "custom" {
            if !config.custom_url.is_empty() {
                url = config.custom_url.clone();
            }
        }

        let mut key_mode = spec.key_mode;
        if name == "openai" && url != OPENAI_DEFAULT_URL {
            key_mode = Optional;
        }
        let mut api_key = None;
        for env_name in spec.key_envs {
            if let Ok(val) = std::env::var(env_name) {
                if !val.is_empty() {
                    api_key = Some(val);
                    break;
                }
            }
        }

        if key_mode == Required && api_key.is_none() {
            let first = spec.key_envs.first().copied().unwrap_or("");
            bail!(
                "{first} not set. Plugin will not function.\nSet {first} or use BASH_AI_PROVIDER=ollama for local models."
            );
        }

        Ok(Self { spec, model, url, api_key, key_mode })
    }
}
