pub mod anthropic;
pub mod custom;
pub mod gemini;
pub mod ollama;
pub mod openai_compat;

use crate::config::Config;
use crate::http::Http;
use crate::registry::ResolvedProvider;
use crate::redact::redact;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

/// Description of one read-only tool exposed to the provider.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// One native tool call requested by the provider.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

/// Content returned to the provider after running a read-only tool.
#[derive(Clone, Debug)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
}

/// One message in the assistant tool loop.
#[derive(Clone, Debug)]
pub enum ToolMessage {
    User(String),
    Assistant { text: String, tool_calls: Vec<ToolCall> },
    Tool(ToolResult),
}

/// Request for one provider turn in the assistant tool loop.
#[derive(Clone, Debug)]
pub struct ToolQuery {
    pub system: String,
    pub messages: Vec<ToolMessage>,
    pub tools: Vec<ToolSpec>,
    pub max_tokens: usize,
    pub max_seconds: u64,
    pub backend: &'static str,
}

/// Provider reply for one turn: answer text plus any requested tool calls.
#[derive(Clone, Debug, Default)]
pub struct AssistantTurn {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
}

fn sanitize_value(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(redact(s)),
        Value::Array(items) => Value::Array(items.iter().map(sanitize_value).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, val)| (k.clone(), sanitize_value(val)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn sanitize(req: &ToolQuery) -> ToolQuery {
    ToolQuery {
        system: redact(&req.system),
        messages: req
            .messages
            .iter()
            .map(|m| match m {
                ToolMessage::User(u) => ToolMessage::User(redact(u)),
                ToolMessage::Assistant { text, tool_calls } => ToolMessage::Assistant {
                    text: redact(text),
                    tool_calls: tool_calls
                        .iter()
                        .map(|c| ToolCall {
                            id: c.id.clone(),
                            name: c.name.clone(),
                            arguments: sanitize_value(&c.arguments),
                        })
                        .collect(),
                },
                ToolMessage::Tool(r) => ToolMessage::Tool(ToolResult {
                    call_id: r.call_id.clone(),
                    name: r.name.clone(),
                    content: redact(&r.content),
                }),
            })
            .collect(),
        tools: req.tools.clone(),
        max_tokens: req.max_tokens,
        max_seconds: req.max_seconds,
        backend: req.backend,
    }
}

/// Run one provider turn in assistant mode. Retries are disabled so the host ceiling
/// covers every request.
pub fn tool_query(
    config: &Config,
    resolved: &ResolvedProvider,
    req: &ToolQuery,
) -> Result<AssistantTurn> {
    let safe = sanitize(req);
    let http = Http::new(safe.max_seconds.max(1), 0)?;
    match resolved.spec.name {
        "anthropic" => anthropic::tool_query(&http, resolved, &safe),
        "gemini" => gemini::tool_query(&http, resolved, &safe),
        "ollama" => ollama::tool_query(&http, resolved, &safe),
        "custom" => custom::tool_query(config, resolved, &safe),
        _ => openai_compat::tool_query(config, &http, resolved, &safe),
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
