use crate::http::Http;
use crate::provider::{AssistantTurn, QueryRequest, ToolMessage, ToolQuery};
use crate::registry::ResolvedProvider;
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

pub fn api_url(resolved: &ResolvedProvider) -> String {
    let base = resolved.url.trim_end_matches('/');
    format!(
        "{base}/v1beta/models/{}:generateContent?key={}",
        resolved.model,
        resolved.api_key.as_deref().unwrap_or("")
    )
}

pub fn query(http: &Http, resolved: &ResolvedProvider, req: &QueryRequest) -> Result<String> {
    let mut body = json!({
        "contents": [{"role": "user", "parts": [{"text": req.user}]}],
        "systemInstruction": {"parts": [{"text": req.system}]},
        "generationConfig": {
            "temperature": 0.3,
            "maxOutputTokens": req.max_tokens,
            "thinkingConfig": {"thinkingBudget": 0}
        }
    });
    let grounding = req.mode == "answer" && req.backend == "gemini";
    if grounding {
        body["tools"] = json!([{"googleSearch": {}}]);
    }
    let headers = [("content-type", "application/json".to_string())];
    let text = http.post_json(&api_url(resolved), &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse response"))?;
    let mut answer = v
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|t| t.as_str())
        .ok_or_else(|| {
            v.pointer("/error/message")
                .and_then(|m| m.as_str())
                .map(|m| anyhow!("API Error: {m}"))
                .unwrap_or_else(|| anyhow!("Error: Unable to parse response"))
        })?
        .to_string();

    if grounding {
        let sources: Vec<&str> = v
            .pointer("/candidates/0/groundingMetadata/groundingChunks")
            .and_then(|c| c.as_array())
            .map(|chunks| {
                chunks
                    .iter()
                    .filter_map(|c| c.pointer("/web/uri").and_then(|u| u.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        if !sources.is_empty() {
            answer.push_str("\n\nSources:\n");
            for uri in sources {
                answer.push_str(&format!(" - {uri}\n"));
            }
            answer = answer.trim_end().to_string();
        }
    }
    Ok(answer)
}

pub fn grounded_search(http: &Http, resolved: &ResolvedProvider, query: &str, max_tokens: usize) -> Result<String> {
    let body = json!({
        "contents": [{"role": "user", "parts": [{"text": query}]}],
        "tools": [{"googleSearch": {}}],
        "generationConfig": {"maxOutputTokens": max_tokens}
    });
    let headers = [("content-type", "application/json".to_string())];
    let text = http.post_json(&api_url(resolved), &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse response"))?;
    let answer = v
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|t| t.as_str())
        .ok_or_else(|| anyhow!("Error: Unable to parse response"))?;
    Ok(format!("Web search results (Google):\n\n{answer}"))
}

pub fn tool_query(http: &Http, resolved: &ResolvedProvider, req: &ToolQuery) -> Result<AssistantTurn> {
    let mut contents: Vec<Value> = Vec::new();
    for m in &req.messages {
        match m {
            ToolMessage::User(text) => contents.push(json!({
                "role": "user",
                "parts": [{"text": text}]
            })),
            ToolMessage::Assistant { text, tool_calls } => {
                let mut parts: Vec<Value> = Vec::new();
                if !text.is_empty() {
                    parts.push(json!({"text": text}));
                }
                for call in tool_calls {
                    parts.push(json!({
                        "functionCall": {"name": call.name, "args": call.arguments}
                    }));
                }
                contents.push(json!({"role": "model", "parts": parts}));
            }
            ToolMessage::Tool(result) => contents.push(json!({
                "role": "user",
                "parts": [{
                    "functionResponse": {
                        "name": result.name,
                        "response": {"result": result.content}
                    }
                }]
            })),
        }
    }
    let declarations: Vec<Value> = req
        .tools
        .iter()
        .map(|t| json!({
            "name": t.name,
            "description": t.description,
            "parameters": t.parameters
        }))
        .collect();
    let body = json!({
        "contents": contents,
        "systemInstruction": {"parts": [{"text": req.system}]},
        "tools": [{"functionDeclarations": declarations}],
        "generationConfig": {
            "temperature": 0.3,
            "maxOutputTokens": req.max_tokens,
            "thinkingConfig": {"thinkingBudget": 0}
        }
    });
    let headers = [("content-type", "application/json".to_string())];
    let text = http.post_json(&api_url(resolved), &headers, &body)?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| anyhow!("Error: Unable to parse response"))?;
    if let Some(err) = v.pointer("/error/message").and_then(|m| m.as_str()) {
        anyhow::bail!("API Error: {err}");
    }
    let parts = v
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
        .ok_or_else(|| anyhow!("Error: Unable to parse response"))?;
    let mut turn = AssistantTurn::default();
    for (i, part) in parts.iter().enumerate() {
        if let Some(t) = part.get("text").and_then(|s| s.as_str()) {
            turn.text.push_str(t);
        }
        if let Some(call) = part.get("functionCall") {
            let name = call.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
            if !name.is_empty() {
                turn.tool_calls.push(crate::provider::ToolCall {
                    id: format!("call_{i}"),
                    name,
                    arguments: call.get("args").cloned().unwrap_or_else(|| json!({})),
                });
            }
        }
    }
    Ok(turn)
}
