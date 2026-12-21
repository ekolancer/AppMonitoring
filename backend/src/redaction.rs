use regex::Regex;
use serde_json::Value;
use std::{borrow::Cow, sync::LazyLock};
use url::Url;

pub(crate) const MASK: &str = "[redacted]";

static PATTERNS: LazyLock<[Regex; 8]> = LazyLock::new(|| {
    [
        // Free-form header lines carry arbitrary credentials and can have embedded spaces.
        r"(?im)(\b(?:authorization|proxy-authorization|cookie|set-cookie)\s*[:=]\s*)[^\r\n]+",
        r#"(?i)(\b(?:bearer|basic)\s+)[a-z0-9._~+/=-]+"#,
        r#"(?i)(\b(?:[a-z0-9_-]*password(?:_hash)?|[a-z0-9_-]*token|api[_-]?key|client[_-]?secret|private[_-]?key|recovery[_-]?code|pic[_-]?contact|e-?mail|phone|chat[_-]?id|totp|otp|mfa[_-]?code|nonce|secret)\b\s*["']?\s*[:=]\s*)(?:"[^"\r\n]*"|'[^'\r\n]*'|[^\s&,;}\"'<>]+)"#,
        r"(?i)(\b[a-z][a-z0-9+.-]*://)[^\s/@]+@",
        r#"(?i)(\bhttps?://[^\s?#<>"']+)[?#][^\s<>"']+"#,
        r"(\b)[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b",
        r"(\b)(?:eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+|[0-9]{6,12}:[A-Za-z0-9_-]{20,})\b",
        r"(?s)(-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----).*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|\z)",
    ]
    .map(|pattern| Regex::new(pattern).expect("static redaction pattern"))
});

pub(crate) fn text(input: &str) -> Cow<'_, str> {
    if !input
        .bytes()
        .any(|byte| matches!(byte, b'@' | b':' | b'=' | b'.' | b' ' | b'-'))
    {
        return Cow::Borrowed(input);
    }
    let mut output = Cow::Borrowed(input);
    for pattern in PATTERNS.iter() {
        if let Cow::Owned(redacted) = pattern.replace_all(&output, "${1}[redacted]") {
            output = Cow::Owned(redacted);
        }
    }
    output
}

/// Evidence identifies a destination by origin. Request paths and parameters can carry credentials.
pub(crate) fn origin(input: &str) -> String {
    Url::parse(input)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .map(|url| format!("{}/", url.origin().ascii_serialization()))
        .unwrap_or_else(|| MASK.into())
}

fn protected_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace('-', "_");
    matches!(
        key.as_str(),
        "authorization"
            | "proxy_authorization"
            | "cookie"
            | "set_cookie"
            | "password"
            | "password_hash"
            | "token"
            | "api_key"
            | "apikey"
            | "accesstoken"
            | "refreshtoken"
            | "clientsecret"
            | "privatekey"
            | "session_id"
            | "secret"
            | "private_key"
            | "chat_id"
            | "telegram_chat_id"
            | "email"
            | "phone"
            | "pic_contact"
            | "recovery_codes"
            | "recovery_code"
            | "setup_key"
            | "mfa_code"
            | "credentials"
            | "database_url"
            | "connection_string"
            | "otp"
            | "totp"
    ) || [
        "_token",
        "_password",
        "_password_hash",
        "_secret",
        "_private_key",
        "_api_key",
    ]
    .iter()
    .any(|suffix| key.ends_with(suffix))
}

pub(crate) fn json(value: &mut Value) {
    match value {
        Value::Object(entries) => {
            for (key, value) in entries {
                if protected_key(key) && !value.is_null() {
                    *value = Value::String(MASK.into());
                } else {
                    json(value);
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(json),
        Value::String(value) => {
            if let Cow::Owned(redacted) = text(value) {
                *value = redacted;
            }
        }
        _ => {}
    }
}

/// Project evidence before storage and again when reading older records.
pub(crate) fn evidence(value: &mut Value) {
    match value {
        Value::Object(entries) => {
            entries.retain(|key, _| {
                !matches!(
                    key.as_str(),
                    "body" | "request_body" | "response_body" | "snippet" | "sample"
                )
            });
            for (key, value) in entries {
                match key.as_str() {
                    "url" | "final_url" | "http_final_url" => {
                        if let Some(url) = value.as_str() {
                            *value = Value::String(origin(url));
                        }
                    }
                    "file_path" => {
                        if let Some(path) = value.as_str() {
                            *value = Value::String(origin(path));
                        }
                    }
                    "ast_findings" | "yara_matches" => {
                        if let Some(findings) = value.as_array_mut() {
                            for finding in findings {
                                if let Some(fields) = finding.as_object_mut() {
                                    let allowed: &[&str] = if key == "ast_findings" {
                                        &["type", "severity", "detail", "lineno"]
                                    } else {
                                        &["rule", "severity"]
                                    };
                                    fields.retain(|name, _| allowed.contains(&name.as_str()));
                                }
                                evidence(finding);
                            }
                        }
                    }
                    "redirect_chain" => {
                        if let Some(urls) = value.as_array_mut() {
                            for item in urls {
                                if let Some(url) = item.as_str() {
                                    *item = Value::String(origin(url));
                                }
                            }
                        }
                    }
                    "evidence" if value.is_string() => *value = Value::String(MASK.into()),
                    _ if protected_key(key) && !value.is_null() => {
                        *value = Value::String(MASK.into())
                    }
                    _ => evidence(value),
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(evidence),
        _ => json(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn credentials_are_removed_without_losing_operational_context() {
        let mut data = json!({"event_id":"event-42", "nested":[{"Password":"fixture-pw","api-key":"fixture-key",
            "description":"TLS failed password='synth words' for operator@example.test",
            "status":"HTTP unavailable", "secret_names":["telegram_bot_token"]}],
            "connection":"postgres://operator:db-secret@db/app",
            "auth":"Authorization: Bearer synth-secret"});
        super::json(&mut data);
        let rendered = data.to_string();
        for marker in [
            "fixture-pw",
            "fixture-key",
            "synth words",
            "operator@example.test",
            "db-secret",
            "synth-secret",
        ] {
            assert!(!rendered.contains(marker));
        }
        assert_eq!(data["event_id"], "event-42");
        assert_eq!(data["nested"][0]["status"], "HTTP unavailable");
        assert_eq!(data["nested"][0]["secret_names"][0], "telegram_bot_token");
    }

    #[test]
    fn legacy_evidence_preserves_origin_status_and_offsets_without_raw_content() {
        let mut data = json!({"url":"https://operator:synthetic@fixture.test/path-secret?other=secret#fragment",
            "status_code":503,"findings":[{"byte_offset":12,"evidence":"<tag opaque-secret>"}],
            "redirect_chain":["https://other.test/hidden?key=value"],"body":"arbitrary private text",
            "headers":{"set-cookie":"session=secret","content-type":"text/html"}});
        evidence(&mut data);
        assert_eq!(data["url"], "https://fixture.test/");
        assert_eq!(data["redirect_chain"][0], "https://other.test/");
        assert_eq!(data["status_code"], 503);
        assert_eq!(data["findings"][0]["byte_offset"], 12);
        assert_eq!(data["findings"][0]["evidence"], MASK);
        assert_eq!(data["headers"]["set-cookie"], MASK);
        assert_eq!(data["headers"]["content-type"], "text/html");
        assert!(data.get("body").is_none());
    }
}
