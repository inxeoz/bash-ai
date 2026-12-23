use crate::config::Config;
use crate::http::Http;
use crate::provider::{extract_openai, QueryRequest};
use crate::registry::ResolvedProvider;
use anyhow::Result;
use serde_json::{json, Value};

fn token_param(model: &str, provider: &str) -> &'static str {
    if provider == "qwen" || provider == "mistral" {
        return "max_tokens";
    }
    if provider == "groq" && (model.starts_with("llama") || model.starts_with("mixtral")) {
        return "max_tokens";
    }
    if model.starts_with("gpt-4") || model.starts_with("gpt-3.5") {
        return "max_tokens";
    }
    "max_completion_tokens"
}

fn supports_temperature(model: &str) -> bool {
    !(model.starts_with("gpt-5")
        || model.starts_with("o1")
        || model.starts_with("o3")
        || model.starts_with("o4"))
}

pub fn query(
    config: &Config,
    http: &Http,
    resolved: &ResolvedProvider,
    req: &QueryRequest,
) -> Result<String> {
    let provider = resolved.spec.name;
    let model = &resolved.model;
    let mut body = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": req.system},
            {"role": "user", "content": req.user}
        ],
        token_param(model, provider): req.max_tokens
    });
    let obj = body.as_object_mut().unwrap();

    if supports_temperature(model) || provider == "grok" {
        obj.insert("temperature".into(), json!(0.3));
    }
    if provider == "openai" {
        match config.openai_thinking.as_str() {
            "0" => { obj.insert("chat_template_kwargs".into(), json!({"enable_thinking": false})); }
            "1" => { obj.insert("chat_template_kwargs".into(), json!({"enable_thinking": true})); }
            _ => {}
        }
        if !config.openai_reasoning_effort.is_empty() {
            obj.insert("reasoning_effort".into(), json!(config.openai_reasoning_effort));
        }
    }
    if provider == "groq" && !config.groq_reasoning_effort.is_empty() {
        obj.insert("reasoning_effort".into(), json!(config.groq_reasoning_effort));
    }
    if provider == "grok" {
        obj.insert("reasoning_effort".into(), json!("none"));
    }

    let mut headers: Vec<(&str, String)> =
        vec![("content-type", "application/json".to_string())];
    if let Some(key) = &resolved.api_key {
        headers.push(("Authorization", format!("Bearer {key}")));
    }
    let text = http.post_json(&resolved.url, &headers, &Value::Object(obj.clone()))?;
    match extract_openai(&text) {
        Ok(out) => Ok(out),
        Err(e) => {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(msg) = v.pointer("/error/message").or_else(|| v.pointer("/error")) {
                    if let Some(m) = msg.as_str() {
                        return Err(anyhow::anyhow!("API Error: {m}"));
                    }
                }
            }
            Err(e)
        }
    }
}
