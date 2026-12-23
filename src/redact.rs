use regex::Regex;
use std::sync::OnceLock;

pub fn redact(text: &str) -> String {
    static PATTERNS: OnceLock<[Regex; 3]> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        [
            Regex::new(r"(?i)(Bearer\s+)[A-Za-z0-9._\-]+").unwrap(),
            Regex::new(r"\b((?:gsk|sk-ant|sk|xai|pk)[_-])[A-Za-z0-9_\-]{6,}").unwrap(),
            Regex::new(r"(?i)\b([A-Za-z_][A-Za-z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\s*=\s*)([^\s;]+)").unwrap(),
        ]
    });
    let mut out = text.to_string();
    out = patterns[0].replace_all(&out, "${1}***REDACTED***").into_owned();
    out = patterns[1].replace_all(&out, "${1}***REDACTED***").into_owned();
    out = patterns[2].replace_all(&out, "${1}***REDACTED***").into_owned();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_bearer_and_keys() {
        let s = "Authorization: Bearer abc.def-123 X-GROQ_API_KEY=gsk_1234567890";
        let r = redact(s);
        assert!(r.contains("Bearer ***REDACTED***"));
        assert!(r.contains("X-GROQ_API_KEY=***REDACTED***"));
        assert!(!r.contains("gsk_1234567890"));
    }
}
