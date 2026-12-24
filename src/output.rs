use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Outcome {
    pub ok: bool,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risky: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub staged: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rendered: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<Vec<crate::terminal::CommandRecord>>,
}

impl Outcome {
    pub fn success(mode: &str, output: String) -> Self {
        Self { ok: true, mode: mode.to_string(), output: Some(output), ..Default::default() }
    }

    pub fn failure(mode: &str, message: String) -> Self {
        Self { ok: false, mode: mode.to_string(), output: Some(message), ..Default::default() }
    }
}
