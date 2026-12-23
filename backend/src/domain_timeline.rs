use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimelineQuery {
    before: Option<String>,
    limit: Option<u32>,
}

#[derive(Deserialize, Serialize)]
struct Cursor {
    at: DateTime<Utc>,
    kind: String,
    generation: i64,
    position: i64,
}

pub(crate) async fn timeline(
    State(state): State<AppState>,
    principal: Principal,
    Path(domain): Path<String>,
    Query(query): Query<TimelineQuery>,
) -> Result<Json<Value>, ApiError> {
    let domain = crate::domains::canonicalize(&domain)?;
    let limit = i64::from(query.limit.unwrap_or(20));
    if !(1..=50).contains(&limit) {
        return Err(ApiError::validation());
    }
    let cursor = query
        .before
        .as_deref()
        .map(|raw| {
            if raw.len() > 256 {
                return Err(ApiError::validation());
            }
            serde_json::from_str::<Cursor>(raw).map_err(|_| ApiError::validation())
        })
        .transpose()?;
    let domain_id: uuid::Uuid = sqlx::query_scalar(
        "SELECT domain_id FROM monitored_domains WHERE domain=$1 AND managed AND retired_at IS NULL",
    )
    .bind(&domain)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;

    let rows = sqlx::query(include_str!("domain-timeline.sql"))
        .bind(domain_id)
        .bind(&domain)
        .bind(principal.role == "admin")
        .bind(cursor.as_ref().map(|cursor| cursor.at))
        .bind(cursor.as_ref().map(|cursor| &cursor.kind))
        .bind(cursor.as_ref().map(|cursor| cursor.generation))
        .bind(cursor.as_ref().map(|cursor| cursor.position))
        .bind(limit + 1)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
    let mut next = None;
    let events: Vec<_> = rows
        .iter()
        .take(limit as usize)
        .map(|row| {
            let cursor = Cursor {
                at: row.get("at"),
                kind: row.get("kind"),
                generation: row.get("generation"),
                position: row.get("position"),
            };
            let data: Value = row.get("data");
            let (importance, changes) = changes(&cursor.kind, &data);
            let id = serde_json::to_string(&cursor).expect("serializable timeline cursor");
            next = Some(id.clone());
            json!({
                "id": id, "kind": cursor.kind, "observed_at": cursor.at,
                "importance": importance, "changes": changes,
            })
        })
        .collect();
    Ok(Json(json!({
        "events":events, "next_cursor": next.filter(|_| rows.len() > limit as usize),
    })))
}

fn change(field: &str, before: &Value, after: &Value) -> Value {
    json!({"field":field,"before":before,"after":after})
}

fn changes(kind: &str, data: &Value) -> (&'static str, Vec<Value>) {
    match kind {
        "dns" => (
            "medium",
            vec![change("addresses", &data["before"], &data["after"])],
        ),
        "redirect" => {
            let before = data["previous_origin"]
                .as_str()
                .map(crate::redaction::origin);
            let after = data["current_origin"]
                .as_str()
                .map(crate::redaction::origin);
            let importance = if before != after { "high" } else { "medium" };
            let mut changes = vec![change("origin", &json!(before), &json!(after))];
            match data["kind"].as_str() {
                Some("added") => changes.push(change("redirected", &json!(false), &json!(true))),
                Some("removed") => changes.push(change("redirected", &json!(true), &json!(false))),
                _ => {}
            }
            if data["path_changed"] == true {
                changes.push(json!({"field":"path","redacted":true}));
            }
            (importance, changes)
        }
        "http_headers" => {
            let changes = data["changes"].as_array().cloned().unwrap_or_default();
            let security_header_changed = changes
                .iter()
                .any(|change| change["field"] != "content-type");
            (
                if security_header_changed {
                    "medium"
                } else {
                    "info"
                },
                changes,
            )
        }
        "config" => ("medium", crate::audit::safe_config_changes(data)),
        _ => {
            let importance = if kind == "renewal" {
                "info"
            } else if data["issuer"] == true
                || matches!(
                    (data["before"]["not_after"].as_str(), data["after"]["not_after"].as_str()),
                    (Some(before), Some(after)) if before > after
                )
            {
                "high"
            } else {
                "medium"
            };
            let fields = ["fingerprint", "issuer", "not_before", "not_after"];
            let changes = fields
                .into_iter()
                .filter_map(|field| {
                    let before = &data["before"][field];
                    let after = &data["after"][field];
                    (before != after).then(|| change(field, before, after))
                })
                .collect();
            (importance, changes)
        }
    }
}
