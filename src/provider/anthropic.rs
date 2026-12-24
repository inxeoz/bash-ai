use crate::http::Http;
use crate::provider::{AssistantTurn, QueryRequest, ToolMessage, ToolQuery};
use crate::registry::ResolvedProvider;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

pub fn query(http: &Http, resolved: &ResolvedProvider, req: &QueryRequest) -> Result<String> {
    let key = resolved.api_key.as_deref().unwrap_or("");
    let body = json!({
        "model": resolved.model,
        "max_tokens": req.max_tokens,
        "system": req.system,
        "messages": [{"role": "user", "content": req.user}]
    });
    let headers = [
        ("x-api-key", key.to_string()),
        ("anthropic-version", "2023-06-01".to_string()),
        ("content-type", "application/json".to_string()),
    ];
    let text = http.post_json(&resolved.url, &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse response"))?;
    if let Some(content) = v.pointer("/content/0/text").and_then(|c| c.as_str()) {
        return Ok(content.to_string());
    }
    if let Some(err) = v.pointer("/error/message").and_then(|m| m.as_str()) {
        bail!("API Error: {err}");
    }
    bail!("Error: Unable to parse response")
}

pub fn tool_query(http: &Http, resolved: &ResolvedProvider, req: &ToolQuery) -> Result<AssistantTurn> {
    let key = resolved.api_key.as_deref().unwrap_or("");
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| match m {
            ToolMessage::User(text) => json!({"role": "user", "content": text}),
            ToolMessage::Assistant { text, tool_calls } => {
                let mut blocks: Vec<Value> = Vec::new();
                if !text.is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                for call in tool_calls {
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": call.arguments
                    }));
                }
                json!({"role": "assistant", "content": blocks})
            }
            ToolMessage::Tool(result) => json!({
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": result.call_id,
                    "content": result.content
                }]
            }),
        })
        .collect();
    let tools: Vec<Value> = req
        .tools
        .iter()
        .map(|t| json!({
            "name": t.name,
            "description": t.description,
            "input_schema": t.parameters
        }))
        .collect();
    let body = json!({
        "model": resolved.model,
        "max_tokens": req.max_tokens,
        "system": req.system,
        "messages": messages,
        "tools": tools
    });
    let headers = [
        ("x-api-key", key.to_string()),
        ("anthropic-version", "2023-06-01".to_string()),
        ("content-type", "application/json".to_string()),
    ];
    let text = http.post_json(&resolved.url, &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse response"))?;
    if let Some(err) = v.pointer("/error/message").and_then(|m| m.as_str()) {
        bail!("API Error: {err}");
    }
    let mut turn = AssistantTurn::default();
    let blocks = v
        .pointer("/content")
        .and_then(|c| c.as_array())
        .ok_or_else(|| anyhow!("Error: Unable to parse response"))?;
    for block in blocks {
        match block.get("type").and_then(|t| t.as_str()) {
            Some("text") => {
                if let Some(s) = block.get("text").and_then(|t| t.as_str()) {
                    turn.text.push_str(s);
                }
            }
            Some("tool_use") => {
                let id = block.get("id").and_then(|s| s.as_str()).unwrap_or("").to_string();
                let name = block.get("name").and_then(|s| s.as_str()).unwrap_or("").to_string();
                if !name.is_empty() {
                    turn.tool_calls.push(crate::provider::ToolCall {
                        id,
                        name,
                        arguments: block.get("input").cloned().unwrap_or_else(|| json!({})),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(turn)
}
