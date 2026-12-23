use crate::http::Http;
use crate::provider::QueryRequest;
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
