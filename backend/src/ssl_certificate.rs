use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(crate) struct Certificate {
    pub fingerprint_sha256: String,
    issuer_fingerprint_sha256: String,
    #[serde(default)]
    issuer: Option<String>,
    pub not_before: DateTime<Utc>,
    pub not_after: DateTime<Utc>,
}

impl Certificate {
    fn timeline_value(&self) -> Value {
        json!({
            "fingerprint": self.fingerprint_sha256,
            "issuer": self.issuer,
            "not_before": self.not_before,
            "not_after": self.not_after,
        })
    }

    pub(crate) fn from_ssl(ssl: &Value) -> Option<Self> {
        Some(Self {
            fingerprint_sha256: ssl["fingerprint_sha256"].as_str()?.to_owned(),
            issuer_fingerprint_sha256: ssl["issuer_fingerprint_sha256"].as_str()?.to_owned(),
            issuer: ssl["issuer"].as_str().map(str::to_owned),
            not_before: ssl["not_before"].as_str()?.parse().ok()?,
            not_after: ssl["not_after"].as_str()?.parse().ok()?,
        })
    }
}

pub(crate) struct Renewal {
    pub previous: Certificate,
    pub current: Certificate,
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
) -> (Option<Value>, Option<Value>, Option<Renewal>) {
    let previous = previous
        .and_then(|value| serde_json::from_value::<State>(value).ok())
        .filter(|state| state.generation == generation);
    let Some(certificate) = current else {
        return (None, previous.and_then(|state| state.last_change), None);
    };
    let mut renewal = None;
    let last_change = match previous {
        Some(state) => {
            let before = state.certificate;
            if before.fingerprint_sha256 == certificate.fingerprint_sha256
                && before.issuer_fingerprint_sha256 == certificate.issuer_fingerprint_sha256
                && before.not_before == certificate.not_before
                && before.not_after == certificate.not_after
            {
                let refreshed = (before.issuer != certificate.issuer).then(|| {
                    json!(State {
                        generation,
                        certificate,
                        last_change: state.last_change.clone(),
                    })
                });
                return (refreshed, state.last_change, None);
            }
            let change = json!({
                "observed_at": observed_at,
                "before": before.timeline_value(),
                "after": certificate.timeline_value(),
                "identity": before.fingerprint_sha256 != certificate.fingerprint_sha256,
                "issuer": before.issuer_fingerprint_sha256 != certificate.issuer_fingerprint_sha256,
                "validity": before.not_before != certificate.not_before || before.not_after != certificate.not_after,
            });
            if before.fingerprint_sha256 != certificate.fingerprint_sha256
                && before.not_after < certificate.not_after
                && before.not_before <= certificate.not_before
            {
                renewal = Some(Renewal {
                    previous: before,
                    current: certificate.clone(),
                });
            }
            Some(change)
        }
        None => None,
    };
    let state = State {
        generation,
        certificate,
        last_change,
    };
    (Some(json!(state)), state.last_change, renewal)
}
