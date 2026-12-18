use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::prompts::{msg, msg_with, Lang, SYSTEM};
use crate::{Error, Result, DEFAULT_MODEL, MODEL_HAIKU, MODEL_OPUS, MODEL_SONNET};

pub const MAX_TOKENS: u32 = 4096;
const URL: &str = "https://api.anthropic.com/v1/messages";
const VERSION: &str = "2023-06-01";
pub const BETA_FALLBACK: &str = "server-side-fallback-2026-07-01";
const MAX_BODY: u64 = 4 * 1024 * 1024;

/// Unknown/empty model ids fall back to the default.
pub fn normalize_model(model: &str) -> &'static str {
    match model.trim() {
        MODEL_SONNET => MODEL_SONNET,
        MODEL_HAIKU => MODEL_HAIKU,
        MODEL_OPUS => MODEL_OPUS,
        _ => DEFAULT_MODEL,
    }
}

pub fn uses_fallback(model: &str) -> bool {
    model != MODEL_HAIKU
}

pub fn build_body(model: &str, user: &str, max_tokens: u32) -> Value {
    let model = normalize_model(model);
    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "system": SYSTEM,
        "messages": [{ "role": "user", "content": user }],
    });
    if uses_fallback(model) {
        body["fallbacks"] = json!("default");
        body["output_config"] = json!({ "effort": "low" });
    }
    body
}

/// Read a 200 response body: refusal check first, then concatenate text blocks.
pub fn parse_response(body: &str, l: Lang) -> Result<String> {
    let v: Value = serde_json::from_str(body).map_err(|_| Error(msg(l, "bad_json").into()))?;
    if v.get("type").and_then(Value::as_str) == Some("error") {
        return Err(error_from_json(0, &v, l));
    }
    if v.get("stop_reason").and_then(Value::as_str) == Some("refusal") {
        let mut m = msg(l, "refusal").to_string();
        if let Some(cat) = v.pointer("/stop_details/category").and_then(Value::as_str) {
            m.push_str(&format!(" ({cat})"));
        }
        return Err(Error(m));
    }
    let text: String = v
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    Ok(text)
}

fn api_message(v: &Value) -> String {
    v.pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(300)
        .collect()
}

/// Map an HTTP status (+ optional error JSON body) to a friendly error.
pub fn map_http_error(status: u16, body: &str, l: Lang) -> Error {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    error_from_json(status, &v, l)
}

fn error_from_json(status: u16, v: &Value, l: Lang) -> Error {
    let status = if status == 0 {
        match v.pointer("/error/type").and_then(Value::as_str) {
            Some("authentication_error") => 401,
            Some("permission_error") => 403,
            Some("not_found_error") => 404,
            Some("rate_limit_error") => 429,
            Some("overloaded_error") => 529,
            _ => 0,
        }
    } else {
        status
    };
    let key = match status {
        401 => "auth",
        403 => "permission",
        404 => "not_found",
        429 => "rate_limit",
        529 => "overloaded",
        _ => "",
    };
    if !key.is_empty() {
        return Error(msg(l, key).into());
    }
    Error(msg_with(
        l,
        "status",
        &[("code", &status.to_string()), ("msg", &api_message(v))],
    ))
}

pub fn call_api(model: &str, user: &str, l: Lang, max_tokens: u32) -> Result<String> {
    let key = crate::keys::get_api_key().ok_or_else(|| Error(msg(l, "no_key").into()))?;
    let model = normalize_model(model);
    let body = build_body(model, user, max_tokens);
    let tls = native_tls::TlsConnector::new().map_err(|_| Error(msg(l, "network").into()))?;
    let agent = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout(Duration::from_secs(120))
        .build();
    let mut req = agent
        .post(URL)
        .set("x-api-key", &key)
        .set("anthropic-version", VERSION)
        .set("content-type", "application/json");
    if uses_fallback(model) {
        req = req.set("anthropic-beta", BETA_FALLBACK);
    }
    match req.send_string(&body.to_string()) {
        Ok(resp) => {
            let mut s = String::new();
            resp.into_reader()
                .take(MAX_BODY)
                .read_to_string(&mut s)
                .map_err(|_| Error(msg(l, "network").into()))?;
            parse_response(&s, l)
        }
        Err(ureq::Error::Status(code, resp)) => {
            let mut s = String::new();
            let _ = resp.into_reader().take(64 * 1024).read_to_string(&mut s);
            Err(map_http_error(code, &s, l))
        }
        Err(_) => Err(Error(msg(l, "network").into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_opus_has_fallbacks_and_effort() {
        let b = build_body("claude-opus-5-5", "hi", 4096);
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["max_tokens"], 4096);
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(b["output_config"]["effort"], "low");
        assert_eq!(b["messages"][0]["role"], "user");
        assert_eq!(b["messages"].as_array().unwrap().len(), 1);
        for k in ["temperature", "top_p", "top_k", "thinking"] {
            assert!(b.get(k).is_none());
        }
    }

    #[test]
    fn body_haiku_is_plain_and_unknown_model_defaults() {
        let b = build_body("claude-haiku-5-5", "hi", 64);
        assert!(b.get("fallbacks").is_none() && b.get("output_config").is_none());
        let b = build_body("gpt-nope", "hi", 64);
        assert_eq!(b["model"], DEFAULT_MODEL);
        assert_eq!(
            build_body("claude-sonnet-5-5", "x", 1)["fallbacks"],
            "default"
        );
    }

    #[test]
    fn parses_text_blocks() {
        let j = r#"{"stop_reason":"end_turn","content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"Hola "},{"type":"text","text":"mundo"}]}"#;
        assert_eq!(parse_response(j, Lang::Es).unwrap(), "Hola mundo");
    }

    #[test]
    fn refusal_checked_before_content() {
        let j = r#"{"stop_reason":"refusal","stop_details":{"category":"cyber"},"content":[{"type":"text","text":"leak"}]}"#;
        let e = parse_response(j, Lang::En).unwrap_err();
        assert_eq!(e.0, "Claude refused the request (cyber)");
        let j2 = r#"{"stop_reason":"refusal","content":[]}"#;
        assert_eq!(
            parse_response(j2, Lang::Es).unwrap_err().0,
            "Claude rechazó la solicitud"
        );
    }

    #[test]
    fn error_json_and_garbage() {
        let j = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        assert_eq!(
            parse_response(j, Lang::En).unwrap_err().0,
            "The Claude API is overloaded; try again in a moment"
        );
        assert!(parse_response("<html>", Lang::En).is_err());
        assert_eq!(parse_response(r#"{"content":[]}"#, Lang::En).unwrap(), "");
    }

    #[test]
    fn http_status_mapping() {
        let body = r#"{"type":"error","error":{"type":"x","message":"boom"}}"#;
        assert_eq!(map_http_error(401, body, Lang::Es).0, "API key inválida");
        assert_eq!(
            map_http_error(429, "", Lang::En).0,
            "Rate limit reached; try again in a moment"
        );
        assert!(map_http_error(529, "", Lang::Es).0.contains("saturada"));
        assert_eq!(
            map_http_error(500, body, Lang::En).0,
            "API error (500): boom"
        );
        assert_eq!(map_http_error(404, body, Lang::En).0, "Model not found");
    }
}
