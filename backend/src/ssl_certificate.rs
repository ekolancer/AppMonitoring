use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, PartialEq, Serialize)]
pub(crate) struct Certificate {
    fingerprint_sha256: String,
    issuer_fingerprint_sha256: String,
    not_before: DateTime<Utc>,
    not_after: DateTime<Utc>,
}

impl Certificate {
    pub(crate) fn from_ssl(ssl: &Value) -> Option<Self> {
        Some(Self {
            fingerprint_sha256: ssl["fingerprint_sha256"].as_str()?.to_owned(),
            issuer_fingerprint_sha256: ssl["issuer_fingerprint_sha256"].as_str()?.to_owned(),
            not_before: ssl["not_before"].as_str()?.parse().ok()?,
            not_after: ssl["not_after"].as_str()?.parse().ok()?,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct State {
    generation: i64,
    certificate: Certificate,
    last_change: Option<Value>,
}

pub(crate) fn observe(
    generation: i64,
    previous: Option<Value>,
    current: Option<Certificate>,
    observed_at: DateTime<Utc>,
) -> (Option<Value>, Option<Value>) {
    let previous = previous
        .and_then(|value| serde_json::from_value::<State>(value).ok())
        .filter(|state| state.generation == generation);
    let Some(certificate) = current else {
        return (None, previous.and_then(|state| state.last_change));
    };
    let last_change = match previous {
        Some(state) => {
            let before = state.certificate;
            if before == certificate {
                return (None, state.last_change);
            }
            Some(json!({
                "observed_at": observed_at,
                "identity": before.fingerprint_sha256 != certificate.fingerprint_sha256,
                "issuer": before.issuer_fingerprint_sha256 != certificate.issuer_fingerprint_sha256,
                "validity": before.not_before != certificate.not_before || before.not_after != certificate.not_after,
            }))
        }
        None => None,
    };
    let state = State {
        generation,
        certificate,
        last_change,
    };
    (Some(json!(state)), state.last_change)
}
