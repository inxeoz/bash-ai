use crate::http::Http;
use crate::provider::{AssistantTurn, QueryRequest, ToolMessage, ToolQuery};
use crate::registry::ResolvedProvider;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

fn base(resolved: &ResolvedProvider) -> String {
    resolved.url.trim_end_matches('/').to_string()
}

pub fn precheck(http: &Http, resolved: &ResolvedProvider) -> Result<()> {
    let url = format!("{}/api/tags", base(resolved));
    match http.get_text(&url, &[], None) {
        Ok(_) => Ok(()),
        Err(_) => bail!(
            "Error: Ollama is not reachable at {}\nStart Ollama with: ollama serve\nIf it's already running, BASH_AI_OLLAMA_URL must be the base URL (e.g. http://localhost:11434, no /v1)",
            resolved.url
        ),
    }
}

pub fn query(http: &Http, resolved: &ResolvedProvider, req: &QueryRequest) -> Result<String> {
    precheck(http, resolved)?;
    let mut body = json!({
        "model": resolved.model,
        "prompt": req.user,
        "system": req.system,
        "stream": false,
        "think": false,
        "options": {"temperature": 0.3}
    });
    if req.mode == "answer" || req.mode == "teach" || req.mode == "explain" {
        body["num_predict"] = json!(req.max_tokens);
    }
    let headers = [("content-type", "application/json".to_string())];
    let text = http.post_json(&format!("{}/api/generate", base(resolved)), &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse Ollama response"))?;
    if let Some(resp) = v.get("response").and_then(|r| r.as_str()) {
        return Ok(resp.trim_start_matches("```bash\n").trim_start_matches("```sh\n").to_string());
    }
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        bail!("Ollama Error: {err}");
    }
    bail!("Error: Unable to parse Ollama response")
}

/// Assistant mode uses `/api/chat`, which supports native tool calls.
pub fn tool_query(http: &Http, resolved: &ResolvedProvider, req: &ToolQuery) -> Result<AssistantTurn> {
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| match m {
            ToolMessage::User(text) => json!({"role": "user", "content": text}),
            ToolMessage::Assistant { text, tool_calls } => {
                let calls: Vec<Value> = tool_calls
                    .iter()
                    .map(|c| json!({
                        "function": {
                            "name": c.name,
                            "arguments": c.arguments
                        }
                    }))
                    .collect();
                json!({"role": "assistant", "content": text, "tool_calls": calls})
            }
            ToolMessage::Tool(result) => json!({
                "role": "tool",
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
        "model": resolved.model,
        "stream": false,
        "think": false,
        "options": {"temperature": 0.3},
        "tools": tools
    });
    body["messages"] = Value::Array(
        std::iter::once(json!({"role": "system", "content": req.system}))
            .chain(messages)
            .collect(),
    );
    let headers = [("content-type", "application/json".to_string())];
    let text = http.post_json(&format!("{}/api/chat", base(resolved)), &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse Ollama response"))?;
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        bail!("Ollama Error: {err}");
    }
    let msg = v
        .get("message")
        .ok_or_else(|| anyhow!("Error: Unable to parse Ollama response"))?;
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
            turn.tool_calls.push(crate::provider::ToolCall {
                id: format!("call_{i}"),
                name: name.to_string(),
                arguments: function
                    .and_then(|f| f.get("arguments"))
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            });
        }
    }
    Ok(turn)
}
