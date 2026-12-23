use crate::http::Http;
use crate::provider::QueryRequest;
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
