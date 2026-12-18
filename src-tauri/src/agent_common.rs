//! Bits shared between agent.rs (vision mode) and agent_uia.rs (UIA mode).
//!
//! Both modes accept the same JSON contract shape from the model:
//!   { "thinking": "...", "<id field>": "<id>", "action": { "type": "...", ... } }
//!
//! The contents of "action" and the name of the id field differ per mode
//! (vision uses `screenshot_id` + screenshot-targeting action fields; UIA
//! uses `view_id` + UIA-targeting fields). The parser code, code-fence
//! stripping, and brace-counting fallback are identical, so they live here.

use anyhow::{anyhow, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;

/// Generic action payload — every field is optional so mode-specific
/// parsers can read just the ones their action types need. Each mode
/// validates required fields after matching on `kind`.
#[derive(Debug, Deserialize)]
pub struct RawAction {
    #[serde(rename = "type")]
    pub kind: String,
    // Vision-mode fields
    #[serde(default)]
    pub x: Option<i64>,
    #[serde(default)]
    pub y: Option<i64>,
    #[serde(default)]
    pub button: Option<String>,
    // Shared (vision + uia)
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub ms: Option<i64>,
    #[serde(default)]
    pub summary: Option<String>,
    // UIA-mode fields
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub amount: Option<i64>,
}

/// Parse a raw model response into the caller's response struct.
/// Handles three things on top of `serde_json::from_str`:
///   1. Strip ```json ... ``` and ``` ... ``` code fences.
///   2. If serde fails on the whole input, find the first balanced
///      `{...}` and try that (LLMs often wrap JSON in prose).
///   3. Surface a clear error if both attempts fail.
///
/// Each mode passes its own response shape as `R` — typically a struct
/// with `thinking`, the mode-specific id field, and `action: RawAction`.
pub fn parse_response<R: DeserializeOwned>(raw: &str) -> Result<R> {
    let primary = strip_code_fences(raw.trim());
    match serde_json::from_str::<R>(primary) {
        Ok(v) => Ok(v),
        Err(first_err) => {
            let extracted = extract_first_json_object(primary)
                .ok_or_else(|| anyhow!("No JSON object found. serde error: {first_err}"))?;
            serde_json::from_str(extracted).map_err(|e| {
                anyhow!("JSON parse failed (primary: {first_err}; extracted block: {e})")
            })
        }
    }
}

pub fn strip_code_fences(s: &str) -> &str {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix("```json") {
        return rest.trim_start().trim_end_matches("```").trim();
    }
    if let Some(rest) = t.strip_prefix("```") {
        return rest.trim_start().trim_end_matches("```").trim();
    }
    t
}

/// Walk the string and return the slice of the first balanced `{...}` block,
/// respecting string literals so braces inside quoted text don't disturb depth.
pub fn extract_first_json_object(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let mut start: Option<usize> = None;
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escape = false;

    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(st) = start {
                        return Some(&s[st..=i]);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct TestResponse {
        thinking: String,
        action: RawAction,
    }

    #[test]
    fn strips_json_code_fence() {
        let raw =
            "```json\n{\"thinking\":\"x\",\"action\":{\"type\":\"key\",\"key\":\"enter\"}}\n```";
        let r: TestResponse = parse_response(raw).unwrap();
        assert_eq!(r.thinking, "x");
        assert_eq!(r.action.kind, "key");
        assert_eq!(r.action.key.as_deref(), Some("enter"));
    }

    #[test]
    fn strips_bare_code_fence() {
        let raw = "```\n{\"thinking\":\"a\",\"action\":{\"type\":\"wait\",\"ms\":500}}\n```";
        let r: TestResponse = parse_response(raw).unwrap();
        assert_eq!(r.action.kind, "wait");
        assert_eq!(r.action.ms, Some(500));
    }

    #[test]
    fn extracts_json_from_prose() {
        let raw = "Sure, here's what I'll do: {\"thinking\":\"y\",\"action\":{\"type\":\"done\",\"summary\":\"all done\"}} hope this helps!";
        let r: TestResponse = parse_response(raw).unwrap();
        assert_eq!(r.action.kind, "done");
        assert_eq!(r.action.summary.as_deref(), Some("all done"));
    }

    #[test]
    fn braces_in_strings_dont_disturb() {
        let raw = r#"{"thinking":"closing }","action":{"type":"type","text":"hello { world"}}"#;
        let r: TestResponse = parse_response(raw).unwrap();
        assert_eq!(r.action.kind, "type");
        assert_eq!(r.action.text.as_deref(), Some("hello { world"));
    }

    #[test]
    fn fails_on_no_json() {
        let raw = "no JSON here, sorry";
        let err = parse_response::<TestResponse>(raw).unwrap_err();
        assert!(err.to_string().contains("No JSON object found"));
    }
}
