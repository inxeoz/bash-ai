use anyhow::{anyhow, bail, Result};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::Value;
use std::time::Duration;

pub struct Http {
    client: Client,
    retries: u32,
}

impl Http {
    pub fn new(max_time: u64, retries: u32) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(max_time))
            .build()?;
        Ok(Self { client, retries })
    }

    pub fn post_json(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: &Value,
    ) -> Result<String> {
        let mut hdrs = HeaderMap::new();
        for (k, v) in headers {
            hdrs.insert(
                reqwest::header::HeaderName::from_bytes(k.as_bytes())?,
                HeaderValue::from_str(v)?,
            );
        }
        let mut last_err = String::new();
        for attempt in 0..=self.retries {
            match self.client.post(url).headers(hdrs.clone()).json(body).send() {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().unwrap_or_default();
                    if status.is_success() {
                        return Ok(text);
                    }
                    if status.is_server_error() && attempt < self.retries {
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                    bail!("{}", api_error(&text, status.as_u16()));
                }
                Err(e) => {
                    last_err = e.to_string();
                    if attempt < self.retries {
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                }
            }
        }
        Err(anyhow!("Error: Failed to connect to API ({last_err})"))
    }

    pub fn get_text(&self, url: &str, query: &[(&str, String)], ua: Option<&str>) -> Result<String> {
        let mut target = url::Url::parse(url)?;
        {
            let mut pairs = target.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        let mut last_err = String::new();
        for attempt in 0..=self.retries {
            let mut req = self.client.get(target.as_str());
            if let Some(agent) = ua {
                req = req.header("user-agent", agent);
            }
            match req.send() {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().unwrap_or_default();
                    if status.is_success() {
                        return Ok(text);
                    }
                    if status.is_server_error() && attempt < self.retries {
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                    bail!("HTTP {}", status.as_u16());
                }
                Err(e) => {
                    last_err = e.to_string();
                    if attempt < self.retries {
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                }
            }
        }
        Err(anyhow!("Error: Failed to connect ({last_err})"))
    }
}

fn api_error(text: &str, status: u16) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        let msg = v
            .pointer("/error/message")
            .or_else(|| v.pointer("/error"))
            .and_then(|m| m.as_str())
            .or_else(|| v.get("message").and_then(|m| m.as_str()));
        if let Some(m) = msg {
            return format!("API Error: {m}");
        }
    }
    format!("API Error: HTTP {status}")
}

pub fn parse_json(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|_| anyhow!("Error: Unable to parse response"))
}
