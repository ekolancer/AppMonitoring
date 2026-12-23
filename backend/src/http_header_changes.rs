use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAX_HEADER_BYTES: usize = 4096;
const HEADERS: [&str; 9] = [
    "content-type",
    "strict-transport-security",
    "content-security-policy",
    "x-frame-options",
    "x-content-type-options",
    "referrer-policy",
    "permissions-policy",
    "cross-origin-opener-policy",
    "cross-origin-resource-policy",
];

#[derive(Deserialize, PartialEq, Serialize)]
struct Header {
    digest: String,
    display: String,
}

type Samples = BTreeMap<String, Option<Header>>;

pub(crate) fn capture(headers: &HeaderMap) -> Value {
    let mut samples: Samples = BTreeMap::new();
    for name in HEADERS {
        let mut values = Vec::new();
        let mut bytes = 0;
        let mut measurable = true;
        for value in headers.get_all(name) {
            bytes += value.as_bytes().len() + 1;
            let Some(value) = value.to_str().ok().filter(|_| bytes <= MAX_HEADER_BYTES) else {
                measurable = false;
                break;
            };
            values.push(value.split_ascii_whitespace().collect::<Vec<_>>().join(" "));
        }
        if !measurable {
            continue;
        }
        let value = values.first().map(|first| {
            let display = safe_display(name, first);
            if name == "content-security-policy" {
                let mut policies: Vec<_> =
                    values.iter().map(|value| canonical_csp(value)).collect();
                policies.sort_unstable();
                policies.dedup();
                let encoded =
                    serde_json::to_vec(&policies).expect("CSP comparison data serializes");
                return Header {
                    digest: format!("{:x}", Sha256::digest(encoded)),
                    display,
                };
            }
            let encoded = serde_json::to_vec(&values).expect("header comparison data serializes");
            Header {
                digest: format!("{:x}", Sha256::digest(encoded)),
                display,
            }
        });
        samples.insert(name.to_owned(), value);
    }
    json!(samples)
}

pub(crate) fn evidence_headers(samples: &Value) -> Value {
    let values: BTreeMap<_, _> = HEADERS
        .into_iter()
        .filter_map(|name| {
            samples[name]["display"]
                .as_str()
                .map(|value| (name, safe_display(name, value)))
        })
        .collect();
    json!(values)
}

fn canonical_csp(value: &str) -> BTreeMap<String, Vec<&str>> {
    let mut policy = BTreeMap::new();
    for directive in value.split(';') {
        let mut tokens = directive.split_ascii_whitespace();
        let Some(name) = tokens.next().map(str::to_ascii_lowercase) else {
            continue;
        };
        if matches!(name.as_str(), "report-to" | "report-uri") {
            continue;
        }
        policy.entry(name).or_insert_with(|| {
            let mut sources: Vec<_> = tokens
                .map(|token| {
                    if token
                        .get(..7)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("'nonce-"))
                    {
                        "'nonce'"
                    } else {
                        token
                    }
                })
                .collect();
            sources.sort_unstable();
            sources.dedup();
            sources
        });
    }
    policy
}

fn safe_display(name: &str, value: &str) -> String {
    let value = value.to_ascii_lowercase();
    let allowed: &[&str] = match name {
        "content-type" => &[
            "text/html",
            "text/plain",
            "application/json",
            "application/xml",
            "application/octet-stream",
            "text/css",
            "text/javascript",
        ],
        "x-frame-options" => &["deny", "sameorigin"],
        "x-content-type-options" => &["nosniff"],
        "referrer-policy" => &[
            "no-referrer",
            "no-referrer-when-downgrade",
            "origin",
            "origin-when-cross-origin",
            "same-origin",
            "strict-origin",
            "strict-origin-when-cross-origin",
            "unsafe-url",
        ],
        "cross-origin-opener-policy" => &[
            "same-origin",
            "same-origin-allow-popups",
            "unsafe-none",
            "noopener-allow-popups",
        ],
        "cross-origin-resource-policy" => &["same-origin", "same-site", "cross-origin"],
        _ => &[],
    };
    if name == "strict-transport-security" {
        let mut max_age = None;
        let mut subdomains = false;
        let mut preload = false;
        for token in value.split(';').map(str::trim) {
            if let Some((key, value)) = token.split_once('=')
                && key.trim() == "max-age"
                && max_age.is_none()
            {
                max_age = value.trim().parse::<u64>().ok();
            }
            subdomains |= token == "includesubdomains";
            preload |= token == "preload";
        }
        if let Some(max_age) = max_age {
            let mut safe = format!("max-age={max_age}");
            if subdomains {
                safe.push_str("; includeSubDomains");
            }
            if preload {
                safe.push_str("; preload");
            }
            return safe;
        }
    }
    let value = if name == "content-type" {
        value.split(';').next().unwrap_or_default().trim()
    } else {
        value.as_str()
    };
    if allowed.contains(&value) {
        value.to_owned()
    } else {
        "present".into()
    }
}

#[derive(Deserialize, Serialize, Default)]
struct State {
    generation: i64,
    samples: Samples,
    last_change: Option<Value>,
}

pub(crate) fn observe(
    generation: i64,
    previous: Option<Value>,
    current: Value,
    observed_at: DateTime<Utc>,
) -> (Option<Value>, Option<Value>) {
    let mut state = previous
        .and_then(|state| serde_json::from_value::<State>(state).ok())
        .filter(|state| state.generation == generation)
        .unwrap_or_else(|| State {
            generation,
            ..State::default()
        });
    let Ok(current) = serde_json::from_value::<Samples>(current) else {
        return (None, state.last_change);
    };
    let mut changes = Vec::new();
    let mut updated = false;
    for (name, after) in current {
        if !HEADERS.contains(&name.as_str()) || state.samples.get(&name) == Some(&after) {
            continue;
        }
        if let Some(before) = state.samples.get(&name) {
            let display =
                |header: &Option<Header>| header.as_ref().map(|header| header.display.clone());
            let before = display(before);
            let after = display(&after);
            if before == after {
                changes.push(json!({"field":name,"redacted":true}));
            } else {
                changes.push(json!({"field":name,"before":before,"after":after}));
            }
        }
        state.samples.insert(name, after);
        updated = true;
    }
    if !changes.is_empty() {
        state.last_change = Some(json!({"observed_at":observed_at,"changes":changes}));
    }
    (updated.then(|| json!(state)), state.last_change)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(csp: &'static str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("content-type", "text/html; charset=UTF-8".parse().unwrap());
        headers.insert("content-security-policy", csp.parse().unwrap());
        headers.insert("set-cookie", "session=fixture-cookie".parse().unwrap());
        headers.insert("authorization", "Bearer fixture-token".parse().unwrap());
        headers.insert(
            "location",
            "https://fixture.example/private".parse().unwrap(),
        );
        headers
    }

    #[test]
    fn captures_only_allowlisted_headers_and_normalizes_volatile_csp() {
        let a = capture(&headers(
            "script-src 'nonce-first' 'self'; default-src 'none'; report-uri /secret-report",
        ));
        let b = capture(&headers(
            "default-src 'none'; script-src 'self' 'nonce-second'; report-uri /other-report",
        ));
        assert_eq!(a, b);
        for marker in [
            "nonce-first",
            "secret-report",
            "fixture-cookie",
            "fixture-token",
            "location",
            "charset",
        ] {
            assert!(!a.to_string().contains(marker));
        }
        let time = "2026-12-22T10:00:00Z".parse().unwrap();
        let (baseline, change) = observe(1, None, a, time);
        assert!(change.is_none());
        let (_, change) = observe(1, baseline.clone(), b, time);
        assert!(change.is_none());

        let mut changed =
            headers("script-src https://private.example 'nonce-third'; default-src 'none'");
        changed.insert(
            "strict-transport-security",
            "max-age=63072000; includeSubDomains".parse().unwrap(),
        );
        let (baseline, change) = observe(1, baseline, capture(&changed), time);
        assert_eq!(
            change.unwrap()["changes"],
            json!([
                {"field":"content-security-policy","redacted":true},
                {"field":"strict-transport-security","before":null,"after":"max-age=63072000; includeSubDomains"},
            ])
        );
        changed.insert(
            "strict-transport-security",
            "x".repeat(MAX_HEADER_BYTES + 1).parse().unwrap(),
        );
        let (next, _) = observe(1, baseline.clone(), capture(&changed), time);
        assert!(next.is_none());
        changed.remove("strict-transport-security");
        let (_, event) = observe(1, baseline, capture(&changed), time);
        assert_eq!(event.unwrap()["changes"][0]["after"], Value::Null);
    }
}
