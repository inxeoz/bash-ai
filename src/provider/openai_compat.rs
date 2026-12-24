use crate::config::Config;
use crate::http::Http;
use crate::provider::{extract_openai, AssistantTurn, QueryRequest, ToolMessage, ToolQuery};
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

/// Build the OpenAI-compatible chat completions body for assistant mode.
pub fn tool_body(
    config: &Config,
    resolved: &ResolvedProvider,
    req: &ToolQuery,
) -> Value {
    let provider = resolved.spec.name;
    let model = &resolved.model;
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| match m {
            ToolMessage::User(text) => json!({"role": "user", "content": text}),
            ToolMessage::Assistant { text, tool_calls } => {
                let calls: Vec<Value> = tool_calls
                    .iter()
                    .map(|c| json!({
                        "id": c.id,
                        "type": "function",
                        "function": {
                            "name": c.name,
                            "arguments": serde_json::to_string(&c.arguments).unwrap_or_else(|_| "{}".into())
                        }
                    }))
                    .collect();
                json!({"role": "assistant", "content": text, "tool_calls": calls})
            }
            ToolMessage::Tool(result) => json!({
                "role": "tool",
                "tool_call_id": result.call_id,
                "name": result.name,
                "content": result.content
            }),
        })
        .collect();
    let tools: Vec<Value> = req
        .tools
        .iter()
        .map(|t| json!({
            "type": "function",
            "function": {
                "name": t.name,
                "description": t.description,
                "parameters": t.parameters
            }
        }))
        .collect();
    let mut body = json!({
        "model": model,
        token_param(model, provider): req.max_tokens,
        "tools": tools,
        "tool_choice": "auto"
    });
    body["messages"] = Value::Array(
        std::iter::once(json!({"role": "system", "content": req.system}))
            .chain(messages)
            .collect(),
    );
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
    body
}

/// Parse an OpenAI-compatible response into assistant text and native tool calls.
pub fn parse_tool_response(text: &str) -> Result<AssistantTurn> {
    let v = crate::http::parse_json(text)?;
    if let Some(msg) = v.pointer("/error/message").and_then(|m| m.as_str()) {
        anyhow::bail!("API Error: {msg}");
    }
    let msg = v
        .pointer("/choices/0/message")
        .ok_or_else(|| anyhow::anyhow!("Error: Unable to parse response"))?;
    let mut turn = AssistantTurn {
        text: msg.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string(),
        tool_calls: Vec::new(),
    };
    if let Some(calls) = msg.get("tool_calls").and_then(|c| c.as_array()) {
        for (i, c) in calls.iter().enumerate() {
            let function = c.get("function");
            let name = function.and_then(|f| f.get("name")).and_then(|s| s.as_str()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let args_str = function
                .and_then(|f| f.get("arguments"))
                .and_then(|a| a.as_str())
                .unwrap_or("{}");
            let arguments = serde_json::from_str(args_str)
                .unwrap_or_else(|_| json!({}));
            let id = c
                .get("id")
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("call_{i}"));
            turn.tool_calls.push(crate::provider::ToolCall {
                id,
                name: name.to_string(),
                arguments,
            });
        }
    }
    Ok(turn)
}

pub fn tool_query(
    config: &Config,
    http: &Http,
    resolved: &ResolvedProvider,
    req: &ToolQuery,
) -> Result<AssistantTurn> {
    let body = tool_body(config, resolved, req);
    let mut headers: Vec<(&str, String)> =
        vec![("content-type", "application/json".to_string())];
    if let Some(key) = &resolved.api_key {
        headers.push(("Authorization", format!("Bearer {key}")));
    }
    let text = http.post_json(&resolved.url, &headers, &body)?;
    parse_tool_response(&text)
}
