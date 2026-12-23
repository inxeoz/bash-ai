use crate::http::Http;
use crate::provider::QueryRequest;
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
