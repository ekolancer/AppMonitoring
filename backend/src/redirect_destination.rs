use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Deserialize, PartialEq, Serialize)]
pub(crate) struct Destination {
    origin: String,
    path_sha256: String,
    redirected: bool,
}

impl Destination {
    pub(crate) fn new(origin: String, path: &str, redirected: bool) -> Self {
        let mut normalized = Vec::with_capacity(path.len());
        let mut remaining = path.as_bytes();
        while let Some((&byte, rest)) = remaining.split_first() {
            if let [b'%', high, low, tail @ ..] = remaining
                && let (Some(high), Some(low)) =
                    ((*high as char).to_digit(16), (*low as char).to_digit(16))
            {
                let decoded = (high * 16 + low) as u8;
                if decoded.is_ascii_alphanumeric() || b"-._~".contains(&decoded) {
                    normalized.push(decoded);
                } else {
                    normalized.extend_from_slice(&[
                        b'%',
                        remaining[1].to_ascii_uppercase(),
                        remaining[2].to_ascii_uppercase(),
                    ]);
                }
                remaining = tail;
            } else {
                normalized.push(byte);
                remaining = rest;
            }
        }
        Self {
            origin,
            path_sha256: format!("{:x}", Sha256::digest(normalized)),
            redirected,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct State {
    generation: i64,
    destination: Destination,
    last_change: Option<Value>,
}

pub(crate) fn observe(
    generation: i64,
    previous: Option<Value>,
    observation: Option<Value>,
    observed_at: DateTime<Utc>,
) -> (Option<Value>, Option<Value>) {
    let previous = previous
        .and_then(|value| serde_json::from_value::<State>(value).ok())
        .filter(|state| state.generation == generation);
    let Some(destination) =
        observation.and_then(|value| serde_json::from_value::<Destination>(value).ok())
    else {
        return (None, previous.and_then(|state| state.last_change));
    };
    if previous
        .as_ref()
        .is_some_and(|state| state.destination == destination)
    {
        return (None, previous.and_then(|state| state.last_change));
    }
    let last_change = previous.and_then(|state| {
        let before = state.destination;
        let kind = match (before.redirected, destination.redirected) {
            (false, true) => "added",
            (true, false) => "removed",
            (true, true) => "destination_changed",
            _ => return state.last_change,
        };
        Some(json!({
            "kind": kind,
            "observed_at": observed_at,
            "previous_origin": crate::redaction::origin(&before.origin),
            "current_origin": crate::redaction::origin(&destination.origin),
            "path_changed": before.path_sha256 != destination.path_sha256,
        }))
    });
    let state = State {
        generation,
        destination,
        last_change,
    };
    (Some(json!(state)), state.last_change)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equivalent_path_escapes_match_without_collapsing_reserved_characters() {
        let destination = |path| Destination::new("https://fixture.example/".into(), path, true);
        assert!(destination("/%7euser/file%2fpart") == destination("/~user/file%2Fpart"));
        assert!(destination("/%7euser/file%2fpart") != destination("/~user/file/part"));
        assert!(destination("/Help") != destination("/help"));
        let initial_time = "2026-11-27T00:00:00Z".parse().unwrap();
        let first = json!(destination("/~user/file%2Fpart"));
        let (state, change) = observe(1, None, Some(first.clone()), initial_time);
        assert!(change.is_none());
        let (next, change) = observe(1, state.clone(), Some(first.clone()), initial_time);
        assert!(next.is_none());
        assert!(change.is_none());
        let (next, change) = observe(2, state, Some(first), initial_time);
        assert_eq!(next.unwrap()["generation"], 2);
        assert!(change.is_none());
    }
}
