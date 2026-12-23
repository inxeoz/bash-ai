pub mod anthropic;
pub mod custom;
pub mod gemini;
pub mod ollama;
pub mod openai_compat;

use crate::config::Config;
use crate::http::Http;
use crate::registry::ResolvedProvider;
use anyhow::Result;

pub struct QueryRequest {
    pub system: String,
    pub user: String,
    pub mode: String,
    pub max_tokens: usize,
    pub backend: &'static str,
}

pub fn query(
    config: &Config,
    resolved: &ResolvedProvider,
    req: &QueryRequest,
) -> Result<String> {
    let max_time = if req.mode == "debrief" {
        config.debrief_timeout
    } else {
        config.curl_max_time
    };
    let retries = if req.mode == "debrief" { 0 } else { config.curl_retry };
    let http = Http::new(max_time, retries)?;

    let raw = match resolved.spec.name {
        "anthropic" => anthropic::query(&http, resolved, req)?,
        "gemini" => gemini::query(&http, resolved, req)?,
        "ollama" => ollama::query(&http, resolved, req)?,
        "custom" => custom::query(config, resolved, req, max_time)?,
        _ => openai_compat::query(config, &http, resolved, req)?,
    };
    Ok(trim(&raw, &req.mode))
}

fn trim(result: &str, mode: &str) -> String {
    let s = result.trim_end_matches(|c: char| c.is_whitespace());
    if mode == "command" {
        s.replace('\n', "")
    } else {
        s.to_string()
    }
}

pub fn extract_openai(text: &str) -> Result<String> {
    let v = crate::http::parse_json(text)?;
    if let Some(content) = v.pointer("/choices/0/message/content").and_then(|c| c.as_str()) {
        return Ok(content.to_string());
    }
    if let Some(msg) = v.pointer("/error/message").and_then(|m| m.as_str()) {
        anyhow::bail!("API Error: {msg}");
    }
    anyhow::bail!("Error: Unable to parse response")
}
