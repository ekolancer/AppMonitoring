use crate::error::ApiError;
use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(crate) fn json(
    request: &HeaderMap,
    epoch: Uuid,
    resource: &str,
    value: &impl Serialize,
) -> Result<Response, ApiError> {
    let body = serde_json::to_vec(value).map_err(|_| ApiError::storage())?;
    let mut digest = Sha256::new();
    digest.update(epoch.as_bytes());
    digest.update(resource.as_bytes());
    digest.update(b"\0");
    if let Some(authorization) = request.get(header::AUTHORIZATION) {
        digest.update(authorization.as_bytes());
    }
    digest.update(b"\0");
    digest.update(&body);
    let opaque = format!("{:x}", digest.finalize());
    let etag = HeaderValue::from_str(&format!("W/\"{opaque}\"")).expect("digest is an HTTP header");

    let mut response = if request
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| matches_etag(value, &opaque))
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        (
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            )],
            body,
        )
            .into_response()
    };
    response.headers_mut().insert(header::ETAG, etag);
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Authorization"));
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn matches_etag(value: &str, opaque: &str) -> bool {
    let mut remaining = value.trim();
    if remaining == "*" {
        return true;
    }

    let mut matched = false;
    while !remaining.is_empty() {
        if let Some(rest) = remaining.strip_prefix(',') {
            remaining = rest.trim_start();
            continue;
        }
        let quoted = remaining.strip_prefix("W/").unwrap_or(remaining);
        let Some((candidate, tail)) = quoted.strip_prefix('"').and_then(|tag| tag.split_once('"'))
        else {
            return false;
        };
        matched |= candidate == opaque;
        remaining = tail.trim_start();
        if !remaining.is_empty() && !remaining.starts_with(',') {
            return false;
        }
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_weak_validators_and_handles_quoted_commas() {
        assert!(matches_etag(" W/\"different,tag\", \"match\" ", "match"));
        assert!(matches_etag("W/\"match\"", "match"));
        assert!(matches_etag("*", "match"));
        assert!(!matches_etag("\"contains,match\"", "match"));
        assert!(!matches_etag("\"match\" invalid", "match"));
    }
}
