use crate::config::Config;
use crate::provider::{extract_openai, QueryRequest};
use crate::registry::ResolvedProvider;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn query(
    config: &Config,
    resolved: &ResolvedProvider,
    req: &QueryRequest,
    max_time: u64,
) -> Result<String> {
    let prompt = format!("{}\n\n{}", req.system, req.user);
    if !config.custom_command.is_empty() {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(&config.custom_command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Error: Failed to open custom command stdin"))?
            .write_all(prompt.as_bytes())?;
        let deadline = Instant::now() + Duration::from_secs(max_time);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    bail!("Error: Custom command timed out");
                }
            }
        }
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            bail!("{}", if err.is_empty() { "Error: Custom command failed".to_string() } else { err });
        }
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }

    if !resolved.url.is_empty() {
        let http = crate::http::Http::new(max_time, config.curl_retry)?;
        let body = json!({
            "model": if config.custom_model.is_empty() { "custom" } else { &config.custom_model },
            "messages": [
                {"role": "system", "content": req.system},
                {"role": "user", "content": req.user}
            ],
            "max_completion_tokens": req.max_tokens
        });
        let mut headers = vec![("content-type", "application/json".to_string())];
        if let Some(key) = &resolved.api_key {
            headers.push(("Authorization", format!("Bearer {key}")));
        }
        let text = http.post_json(&resolved.url, &headers, &Value::Object(
            body.as_object().cloned().unwrap_or_default()
        ))?;
        return extract_openai(&text);
    }

    bail!("Custom provider needs BASH_AI_CUSTOM_COMMAND or BASH_AI_CUSTOM_URL.")
}
