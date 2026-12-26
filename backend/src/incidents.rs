use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    routing::{get, post, put},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, QueryBuilder, Row};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    domain: Option<String>,
    q: Option<String>,
    resolved: Option<bool>,
    status: Option<String>,
    from: Option<String>,
    to: Option<String>,
    severity: Option<String>,
    failure_kind: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
}

struct IncidentFilters {
    domain: Option<String>,
    q: Option<String>,
    resolved: Option<bool>,
    acknowledged: bool,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    severity: Option<String>,
    failure_kind: Option<String>,
    limit: i64,
    offset: i64,
}

impl Filters {
    fn normalize(self) -> Result<IncidentFilters, ApiError> {
        let domain = self
            .domain
            .as_deref()
            .map(crate::domains::canonicalize)
            .transpose()?;
        let q = self.q.map(|value| value.trim().to_lowercase());
        if let Some(term) = &q
            && (!(2..=255).contains(&term.chars().count()) || term.chars().any(char::is_control))
        {
            return Err(ApiError::validation());
        }
        let status = match self.status.as_deref() {
            None | Some("all") => None,
            Some("open" | "acknowledged") => Some(false),
            Some("resolved") => Some(true),
            _ => return Err(ApiError::validation()),
        };
        if self.resolved.is_some() && status.is_some() && self.resolved != status {
            return Err(ApiError::validation());
        }
        let parse_time = |value: String| {
            DateTime::parse_from_rfc3339(&value)
                .map(|parsed| parsed.with_timezone(&Utc))
                .map_err(|_| ApiError::validation())
        };
        let from = self.from.map(parse_time).transpose()?;
        let to = self.to.map(parse_time).transpose()?;
        let limit = self.limit.unwrap_or(50);
        let offset = self.offset.unwrap_or(0);
        if from.zip(to).is_some_and(|(from, to)| from >= to)
            || self
                .severity
                .as_deref()
                .is_some_and(|value| !matches!(value, "critical" | "high" | "medium" | "low"))
            || self.failure_kind.as_deref().is_some_and(|value| {
                value != "unclassified" && !crate::incident_severity::FAILURE_KINDS.contains(&value)
            })
            || !(1..=1000).contains(&limit)
            || offset > 100000
        {
            return Err(ApiError::validation());
        }
        Ok(IncidentFilters {
            domain,
            q,
            resolved: self.resolved.or(status),
            acknowledged: self.status.as_deref() == Some("acknowledged"),
            from,
            to,
            severity: self.severity,
            failure_kind: self.failure_kind,
            limit: i64::from(limit),
            offset: i64::from(offset),
        })
    }
}

impl IncidentFilters {
    fn query(&self, select: &str) -> QueryBuilder<'_, Postgres> {
        let mut query = QueryBuilder::new(select);
        query.push(" FROM monitor_incidents i WHERE true");
        if let Some(domain) = &self.domain {
            query.push(" AND domain=").push_bind(domain);
        }
        // Match only fields visible to every incident reader. Treat % and _ literally.
        if let Some(q) = &self.q {
            query
                .push(" AND strpos(lower(concat_ws(' ',i.domain,i.incident_id::text,i.severity,i.failure_kind)),")
                .push_bind(q)
                .push(")>0");
        }
        if let Some(resolved) = self.resolved {
            query.push(" AND resolved=").push_bind(resolved);
        }
        if self.acknowledged {
            query.push(" AND acknowledged_at IS NOT NULL");
        }
        if let Some(from) = self.from {
            query.push(" AND opened_at>=").push_bind(from);
        }
        if let Some(to) = self.to {
            query.push(" AND opened_at<").push_bind(to);
        }
        if let Some(severity) = &self.severity {
            query.push(" AND severity=").push_bind(severity);
        }
        match self.failure_kind.as_deref() {
            Some("unclassified") => {
                query.push(" AND failure_kind IS NULL");
            }
            Some(kind) => {
                query.push(" AND failure_kind=").push_bind(kind);
            }
            None => {}
        }
        query
    }
}

const RECURRENCE_WINDOW_HOURS: i32 = 168;
const RECURRENCE_LIMIT: usize = 20;
const PRIOR_INCIDENT: &str = "
    FROM monitor_incidents previous
    WHERE previous.domain_id=i.domain_id
        AND previous.opening_failure_kind=i.opening_failure_kind
        AND previous.resolved AND previous.resolved_at<=i.opened_at
        AND previous.opened_at<i.opened_at
        AND previous.opened_at>=i.opened_at-make_interval(hours => ";

async fn list(
    State(state): State<AppState>,
    _principal: Principal,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(load(&state.pool, filters).await?))
}
async fn load(pool: &PgPool, filters: Filters) -> Result<Value, ApiError> {
    let filters = filters.normalize()?;
    let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let total = filters
        .query("SELECT count(*)")
        .build_query_scalar::<i64>()
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let mut page = filters.query(
        "WITH page AS MATERIALIZED (SELECT incident_id,domain_id,domain,opened_at,first_failed_at,resolved_at,resolved,trigger_reason,severity,failure_kind,opening_failure_kind,
            acknowledged_by_user_id,acknowledged_by,acknowledged_at,
            CASE WHEN resolved AND resolved_at>=opened_at
                THEN EXTRACT(EPOCH FROM resolved_at-opened_at)::float8 END AS duration_seconds",
    );
    page.push(" ORDER BY opened_at DESC,incident_id DESC LIMIT ")
        .push_bind(filters.limit)
        .push(" OFFSET ")
        .push_bind(filters.offset)
        .push(") SELECT i.*, EXISTS(SELECT 1 ")
        .push(PRIOR_INCIDENT)
        .push_bind(RECURRENCE_WINDOW_HOURS)
        .push(")) AS recurring FROM page i ORDER BY opened_at DESC,incident_id DESC");
    let rows = page
        .build()
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let incidents: Vec<Value> = rows.into_iter().map(|row| json!({
        "incident_id":row.get::<uuid::Uuid,_>("incident_id"),
        "domain":row.get::<String,_>("domain"),
        "opened_at":row.get::<DateTime<Utc>,_>("opened_at"),
        "confirmed_at":row.get::<DateTime<Utc>,_>("opened_at"),
        "first_failed_at":row.get::<Option<DateTime<Utc>>,_>("first_failed_at"),
        "resolved_at":row.get::<Option<DateTime<Utc>>,_>("resolved_at"),
        "resolved":row.get::<bool,_>("resolved"),
        "trigger_reason":crate::redaction::text(&row.get::<String,_>("trigger_reason")),
        "severity":row.get::<String,_>("severity"),
        "failure_kind":row.get::<Option<String>,_>("failure_kind"),
        "recurring":row.get::<bool,_>("recurring"),
        "acknowledged_by_user_id":row.get::<Option<uuid::Uuid>,_>("acknowledged_by_user_id"),
        "acknowledged_by":row.get::<Option<String>,_>("acknowledged_by"),
        "acknowledged_at":row.get::<Option<DateTime<Utc>>,_>("acknowledged_at"),
        "duration_seconds":row.get::<Option<f64>,_>("duration_seconds"),
    })).collect();
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(json!({"incidents":incidents,"total":total,"limit":filters.limit,"offset":filters.offset}))
}
async fn recurrence(
    State(state): State<AppState>,
    _principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    let mut query = QueryBuilder::<Postgres>::new(
        "SELECT i.opening_failure_kind,
            ARRAY(SELECT jsonb_build_object('incident_id',previous.incident_id,
                'opened_at',previous.opened_at,'resolved_at',previous.resolved_at)",
    );
    query
        .push(PRIOR_INCIDENT)
        .push_bind(RECURRENCE_WINDOW_HOURS)
        .push(") ORDER BY previous.opened_at DESC,previous.incident_id DESC LIMIT ")
        .push_bind((RECURRENCE_LIMIT + 1) as i64)
        .push(") AS previous_incidents FROM monitor_incidents i WHERE i.incident_id=")
        .push_bind(incident_id);
    let row = query
        .build()
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::storage_from)?
        .ok_or_else(ApiError::not_found)?;
    let mut previous = row.get::<Vec<Value>, _>("previous_incidents");
    let truncated = previous.len() > RECURRENCE_LIMIT;
    previous.truncate(RECURRENCE_LIMIT);
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "window_hours":RECURRENCE_WINDOW_HOURS,
            "failure_kind":row.get::<Option<String>,_>("opening_failure_kind"),
            "previous_incidents":previous,
            "truncated":truncated,
        })),
    ))
}

async fn first_failure_evidence(
    State(state): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    principal.require_admin()?;
    let evidence = sqlx::query_scalar::<_, Value>(
        "SELECT jsonb_build_object('incident_id',incident_id,'confirmed_at',opened_at,
            'expires_at',first_failure_evidence_expires_at,'evidence',first_failure_evidence)
         FROM monitor_incidents WHERE incident_id=$1 AND first_failure_evidence IS NOT NULL
            AND first_failure_evidence_expires_at>statement_timestamp()",
    )
    .bind(incident_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(evidence)))
}

async fn acknowledge(
    State(state): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let (resolved, acknowledged): (bool, bool) = sqlx::query_as(
        "SELECT resolved,acknowledged_at IS NOT NULL FROM monitor_incidents WHERE incident_id=$1 FOR UPDATE",
    )
    .bind(incident_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    if acknowledged {
        return Err(ApiError::conflict(
            "INCIDENT_ALREADY_ACKNOWLEDGED",
            "Incident already acknowledged",
        ));
    }
    if resolved {
        return Err(ApiError::conflict(
            "INCIDENT_ALREADY_RECOVERED",
            "Incident already recovered",
        ));
    }
    let acknowledged_at = sqlx::query_scalar::<_, DateTime<Utc>>(
        "UPDATE monitor_incidents SET acknowledged_by_user_id=$2,acknowledged_by=$3,
            acknowledged_at=clock_timestamp() WHERE incident_id=$1 RETURNING acknowledged_at",
    )
    .bind(incident_id)
    .bind(principal.user_id)
    .bind(&principal.username)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "incident.acknowledge",
        &incident_id.to_string(),
        &json!({"user_id":principal.user_id,"acknowledged_at":acknowledged_at}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(json!({
        "incident_id":incident_id,"acknowledged_by_user_id":principal.user_id,
        "acknowledged_by":principal.username,"acknowledged_at":acknowledged_at,
    })))
}

const MAX_NOTE_BYTES: usize = 4000;

fn normalize_investigation_text(input: &str) -> Result<String, ApiError> {
    let normalized = input.replace("\r\n", "\n");
    let body = normalized.trim();
    if body.is_empty()
        || body.len() > MAX_NOTE_BYTES
        || body
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(ApiError::validation());
    }
    Ok(body.to_owned())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddNote {
    body: String,
}

async fn add_note(
    State(state): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
    Json(input): Json<AddNote>,
) -> Result<
    (
        StatusCode,
        [(header::HeaderName, &'static str); 1],
        Json<Value>,
    ),
    ApiError,
> {
    let body = normalize_investigation_text(&input.body)?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let (note_id, created_at): (i64, DateTime<Utc>) = sqlx::query_as(
        "INSERT INTO monitor_incident_notes(incident_id,author_user_id,author,body)
         SELECT incident_id,$2,$3,$4 FROM monitor_incidents WHERE incident_id=$1
         RETURNING id,created_at",
    )
    .bind(incident_id)
    .bind(principal.user_id)
    .bind(&principal.username)
    .bind(&body)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "incident.note.add",
        &incident_id.to_string(),
        &json!({"note_id":note_id,"user_id":principal.user_id}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "note_id":note_id,"incident_id":incident_id,"body":body,
            "author":principal.username,"author_user_id":principal.user_id,"created_at":created_at,
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CorrectiveActionInput {
    action: String,
    outcome: String,
}

async fn add_corrective_action(
    State(state): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
    Json(input): Json<CorrectiveActionInput>,
) -> Result<
    (
        StatusCode,
        [(header::HeaderName, &'static str); 1],
        Json<Value>,
    ),
    ApiError,
> {
    let action = normalize_investigation_text(&input.action)?;
    let outcome = normalize_investigation_text(&input.outcome)?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let (id, created_at): (i64, DateTime<Utc>) = sqlx::query_as(
        "INSERT INTO monitor_incident_corrective_actions(incident_id,author_user_id,author,action,outcome)
         SELECT incident_id,$2,$3,$4,$5 FROM monitor_incidents WHERE incident_id=$1
         RETURNING id,created_at",
    )
    .bind(incident_id).bind(principal.user_id).bind(&principal.username).bind(&action).bind(&outcome)
    .fetch_optional(&mut *tx).await.map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "incident.corrective_action.add",
        &incident_id.to_string(),
        &json!({"action_id":id,"user_id":principal.user_id}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "action_id":id,"incident_id":incident_id,"action":action,"outcome":outcome,
            "author":principal.username,"author_user_id":principal.user_id,"created_at":created_at,
        })),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum IncidentChangeKind {
    Deployment,
    Rollback,
    Configuration,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeMarkerInput {
    change_kind: IncidentChangeKind,
    version: String,
    note: String,
    occurred_at: Option<DateTime<Utc>>,
}

async fn add_change_marker(
    State(state): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
    Json(input): Json<ChangeMarkerInput>,
) -> Result<
    (
        StatusCode,
        [(header::HeaderName, &'static str); 1],
        Json<Value>,
    ),
    ApiError,
> {
    let change_kind = match input.change_kind {
        IncidentChangeKind::Deployment => "deployment",
        IncidentChangeKind::Rollback => "rollback",
        IncidentChangeKind::Configuration => "configuration",
    };
    let version = input.version.trim();
    if version.is_empty() || version.len() > 128 || version.chars().any(char::is_control) {
        return Err(ApiError::validation());
    }
    let note = normalize_investigation_text(&input.note)?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let recorded_at: DateTime<Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let occurred_at = input.occurred_at.unwrap_or(recorded_at);
    if occurred_at > recorded_at {
        return Err(ApiError::validation());
    }
    let (id, occurred_at): (i64, DateTime<Utc>) = sqlx::query_as(
        "INSERT INTO monitor_incident_change_markers
            (incident_id,change_kind,version,note,author_user_id,author,occurred_at,recorded_at)
         SELECT incident_id,$2,$3,$4,$5,$6,$7,$8 FROM monitor_incidents WHERE incident_id=$1
         RETURNING id,occurred_at",
    )
    .bind(incident_id)
    .bind(change_kind)
    .bind(version)
    .bind(&note)
    .bind(principal.user_id)
    .bind(&principal.username)
    .bind(occurred_at)
    .bind(recorded_at)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "incident.change_marker.add",
        &incident_id.to_string(),
        &json!({"marker_id":id,"change_kind":change_kind,"user_id":principal.user_id}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "marker_id":id,"incident_id":incident_id,"change_kind":change_kind,
            "version":version,"note":note,"author":principal.username,
            "author_user_id":principal.user_id,"occurred_at":occurred_at,"recorded_at":recorded_at,
        })),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RcaStatus {
    Suspected,
    Verified,
}

impl RcaStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Suspected => "suspected",
            Self::Verified => "verified",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RcaInput {
    status: RcaStatus,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RcaUpdate {
    revision: i64,
    // A missing field is invalid. An explicit null clears the RCA.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    rca: Option<RcaInput>,
}

#[derive(sqlx::FromRow)]
struct RcaRow {
    rca_revision: i64,
    rca_status: Option<String>,
    rca_body: Option<String>,
    rca_updated_by_user_id: Option<uuid::Uuid>,
    rca_updated_by: Option<String>,
    rca_updated_at: Option<DateTime<Utc>>,
}

impl RcaRow {
    fn value(&self) -> Value {
        self.rca_status.as_ref().map_or(Value::Null, |status| json!({
            "status":status,"body":self.rca_body,"updated_by_user_id":self.rca_updated_by_user_id,
            "updated_by":self.rca_updated_by,"updated_at":self.rca_updated_at,
        }))
    }
}

async fn update_rca(
    State(state): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
    Json(input): Json<RcaUpdate>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    if input.revision < 0 {
        return Err(ApiError::validation());
    }
    let status = input.rca.as_ref().map(|rca| rca.status.as_str());
    let body = input
        .rca
        .as_ref()
        .map(|rca| normalize_investigation_text(&rca.body))
        .transpose()?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let before = sqlx::query_as::<_, RcaRow>(
        "SELECT rca_revision,rca_status,rca_body,rca_updated_by_user_id,rca_updated_by,rca_updated_at
         FROM monitor_incidents WHERE incident_id=$1 FOR UPDATE",
    )
    .bind(incident_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    if before.rca_revision != input.revision {
        return Err(ApiError::conflict(
            "INCIDENT_RCA_CONFLICT",
            "Incident RCA changed",
        ));
    }
    let after = if before.rca_status.as_deref() == status && before.rca_body == body {
        before
    } else {
        let after = sqlx::query_as::<_, RcaRow>(
            "UPDATE monitor_incidents SET rca_revision=rca_revision+1,rca_status=$2,rca_body=$3,
                 rca_updated_by_user_id=$4,rca_updated_by=$5,
                 rca_updated_at=CASE WHEN $2::text IS NOT NULL THEN clock_timestamp() END
             WHERE incident_id=$1
             RETURNING rca_revision,rca_status,rca_body,rca_updated_by_user_id,rca_updated_by,rca_updated_at",
        )
        .bind(incident_id).bind(status).bind(&body)
        .bind(status.map(|_| principal.user_id))
        .bind(status.map(|_| principal.username.as_str()))
        .fetch_one(&mut *tx).await.map_err(ApiError::storage_from)?;
        crate::audit::record(
            &mut tx,
            &principal.username,
            "incident.rca.update",
            &incident_id.to_string(),
            &json!({"previous_status":before.rca_status,"status":after.rca_status,
                "revision":after.rca_revision,"user_id":principal.user_id}),
        )
        .await?;
        after
    };
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "rca_revision":after.rca_revision,"rca":after.value(),
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TimelineQuery {
    after: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TimelineCursor {
    at: DateTime<Utc>,
    rank: i32,
    position: i64,
}

async fn load_timeline_rows(
    conn: &mut sqlx::PgConnection,
    incident_id: uuid::Uuid,
    cursor: Option<&TimelineCursor>,
    limit: i64,
) -> Result<Vec<sqlx::postgres::PgRow>, ApiError> {
    sqlx::query(include_str!("incident-timeline.sql"))
        .bind(incident_id)
        .bind(cursor.map(|cursor| cursor.at))
        .bind(cursor.map(|cursor| cursor.rank))
        .bind(cursor.map(|cursor| cursor.position))
        .bind(limit)
        .fetch_all(conn)
        .await
        .map_err(ApiError::storage_from)
}

pub(crate) async fn incident_report_rows(
    conn: &mut sqlx::PgConnection,
    incident_id: uuid::Uuid,
    limit: i64,
) -> Result<(sqlx::postgres::PgRow, Vec<sqlx::postgres::PgRow>), ApiError> {
    let header = sqlx::query(
        "SELECT domain,severity,resolved,opened_at,first_failed_at,resolved_at,
                rca_status,rca_body,rca_updated_by,rca_updated_at
         FROM monitor_incidents WHERE incident_id=$1",
    )
    .bind(incident_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let events = load_timeline_rows(conn, incident_id, None, limit).await?;
    Ok((header, events))
}

async fn timeline(
    State(state): State<AppState>,
    _principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
    Query(query): Query<TimelineQuery>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    let limit = query.limit.unwrap_or(50);
    if !(1..=100).contains(&limit) {
        return Err(ApiError::validation());
    }
    let cursor = query
        .after
        .as_deref()
        .map(|after| {
            if after.len() > 160 {
                return Err(ApiError::validation());
            }
            let cursor: TimelineCursor =
                serde_json::from_str(after).map_err(|_| ApiError::validation())?;
            match (cursor.rank, cursor.position) {
                (0 | 4..=8, 1..) | (1..=3, 0) => Ok(cursor),
                _ => Err(ApiError::validation()),
            }
        })
        .transpose()?;

    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let incident = sqlx::query(
        "SELECT domain,rca_revision,rca_status,rca_body,rca_updated_by_user_id,rca_updated_by,rca_updated_at
         FROM monitor_incidents WHERE incident_id=$1",
    )
    .bind(incident_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let rca = <RcaRow as sqlx::FromRow<_>>::from_row(&incident).map_err(ApiError::storage_from)?;
    let domain: String = incident.get("domain");
    let rows = load_timeline_rows(&mut tx, incident_id, cursor.as_ref(), limit + 1).await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    let mut last = None;
    let events: Vec<_> = rows
        .iter()
        .take(limit as usize)
        .map(|row| {
            let cursor = TimelineCursor {
                at: row.get("at"),
                rank: row.get("rank"),
                position: row.get("position"),
            };
            let id = serde_json::to_string(&cursor).expect("serializable incident timeline cursor");
            let event = json!({
                "id":id,"at":cursor.at,"kind":row.get::<String,_>("kind"),
                "details":row.get::<Value,_>("details"),
            });
            last = Some(id);
            event
        })
        .collect();
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "incident_id":incident_id,"domain":domain,"events":events,
            "rca_revision":rca.rca_revision,"rca":rca.value(),
            "next_cursor":last.filter(|_| rows.len() > limit as usize),
        })),
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/incidents", get(list))
        .route(
            "/incidents/{incident_id}/evidence",
            get(first_failure_evidence),
        )
        .route("/incidents/{incident_id}/acknowledge", post(acknowledge))
        .route("/incidents/{incident_id}/timeline", get(timeline))
        .route("/incidents/{incident_id}/recurrence", get(recurrence))
        .route("/incidents/{incident_id}/notes", post(add_note))
        .route(
            "/incidents/{incident_id}/corrective-actions",
            post(add_corrective_action),
        )
        .route(
            "/incidents/{incident_id}/change-markers",
            post(add_change_marker),
        )
        .route("/incidents/{incident_id}/rca", put(update_rca))
        .route(
            "/incidents/{incident_id}/correlations",
            get(crate::incident_correlation::list),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_filters_reject_conflicts_and_preserve_unknown() {
        assert!(
            Filters {
                limit: Some(1001),
                ..Default::default()
            }
            .normalize()
            .is_err()
        );
        assert!(
            Filters {
                offset: Some(100001),
                ..Default::default()
            }
            .normalize()
            .is_err()
        );
        assert!(
            Filters {
                status: Some("invalid".into()),
                ..Default::default()
            }
            .normalize()
            .is_err()
        );
        assert!(
            Filters {
                status: Some("open".into()),
                resolved: Some(true),
                ..Default::default()
            }
            .normalize()
            .is_err()
        );
        let filters = Filters {
            domain: Some("EXAMPLE.COM.".into()),
            status: Some("open".into()),
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert_eq!(filters.domain.as_deref(), Some("example.com"));
        assert_eq!(filters.resolved, Some(false));
        assert_eq!((filters.limit, filters.offset), (50, 0));
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn incident_pagination_filtering_and_open_duration_are_exact() {
        use sqlx::postgres::PgPoolOptions;
        use uuid::Uuid;
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        assert!(
            url::Url::parse(&url)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("incidents_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(3)
            .after_connect(move |c, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(format!("{search},public"))
                        .execute(c)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let did = Uuid::new_v4();
        sqlx::query("INSERT INTO monitored_domains(domain,domain_id,added_at) VALUES('example.com',$1,clock_timestamp())").bind(did).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason,resolved,resolved_at) VALUES($1,$2,'example.com',1,1,'2026-11-26T01:00:00Z','HTTP unavailable',true,'2026-11-26T03:00:00Z'),($3,$2,'example.com',1,2,'2026-11-27T01:00:00Z','HTTP unavailable',false,NULL)").bind(Uuid::new_v4()).bind(did).bind(Uuid::new_v4()).execute(&pool).await.unwrap();
        let page = load(
            &pool,
            Filters {
                limit: Some(1),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(page["total"], 2);
        assert_eq!(page["incidents"].as_array().unwrap().len(), 1);
        assert_eq!(page["incidents"][0]["duration_seconds"], Value::Null);
        assert_eq!(page["incidents"][0]["resolved_at"], Value::Null);
        let page = load(
            &pool,
            Filters {
                limit: Some(1),
                offset: Some(1),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(page["incidents"][0]["duration_seconds"], 7200.0);
        let resolved = load(
            &pool,
            Filters {
                domain: Some("EXAMPLE.COM.".into()),
                resolved: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(resolved["total"], 1);
        let empty = load(
            &pool,
            Filters {
                domain: Some("missing.example".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(empty["total"], 0);
        assert_eq!(empty["incidents"], json!([]));
        assert!(page["incidents"][0]["first_failed_at"].is_null());
        sqlx::query(
            "UPDATE monitor_incidents SET first_failure_evidence='{}',
                first_failure_evidence_expires_at=CASE WHEN resolved
                    THEN now()-interval '1 hour' ELSE now()+interval '1 hour' END",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO alert_state(domain,first_failure_evidence,first_failure_evidence_expires_at)
             VALUES('example.com','{}',now()-interval '1 hour')",
        )
        .execute(&pool)
        .await
        .unwrap();
        crate::incident_evidence::purge_expired(&pool)
            .await
            .unwrap();
        let (expired, live, pending): (bool, bool, bool) = sqlx::query_as(
            "SELECT
                (SELECT first_failure_evidence IS NULL FROM monitor_incidents WHERE resolved),
                (SELECT first_failure_evidence IS NOT NULL FROM monitor_incidents WHERE NOT resolved),
                (SELECT first_failure_evidence IS NULL FROM alert_state WHERE domain='example.com')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(expired && live && pending);
        use crate::{
            app::{self, AppState},
            auth::{AuthOptions, AuthService},
            configuration::ConfigurationService,
        };
        use axum::{
            body::{Body, to_bytes},
            http::{Request, StatusCode},
        };
        use std::{collections::BTreeMap, sync::Arc};
        use tower::ServiceExt;
        async fn get(
            router: &axum::Router,
            path: &str,
            token: Option<&str>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder().uri(path);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            let response = router
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let body = to_bytes(response.into_body(), 65536).await.unwrap();
            (status, serde_json::from_slice(&body).unwrap())
        }
        let auth = Arc::new(
            AuthService::new(AuthOptions {
                signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
                active_kid: "test".into(),
                issuer: "test".into(),
                audience: "test".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        );
        let mut tokens = Vec::new();
        for (username, role) in [("reader", "user"), ("administrator", "admin")] {
            let uid:Uuid=sqlx::query_scalar("INSERT INTO users(username,password_hash,role) VALUES($1,'unused-login-fixture',$2) RETURNING user_id").bind(username).bind(role).fetch_one(&pool).await.unwrap();
            tokens.push(auth.issue_token(username, uid, role, 1).unwrap());
        }
        let configuration = Arc::new(ConfigurationService::new([23; 32], "test".into()).unwrap());
        configuration.initialize(&pool).await.unwrap();
        let router = app::router(AppState::new(pool.clone(), auth, configuration));
        for path in ["/incidents", "/incidents?q=example", "/monitor/status"] {
            assert_eq!(get(&router, path, None).await.0, StatusCode::UNAUTHORIZED);
        }
        for token in &tokens {
            let (code, body) = get(
                &router,
                "/incidents?domain=example.com&status=open&limit=1",
                Some(token),
            )
            .await;
            assert_eq!(code, StatusCode::OK);
            assert_eq!(body["total"], 1);
            assert_eq!(body["incidents"][0]["duration_seconds"], Value::Null);
            let id = body["incidents"][0]["incident_id"].as_str().unwrap();
            for (term, expected) in [
                ("AMPLE.CO", 2),
                (id, 1),
                ("%25%25", 0),
                ("unavailable%20private", 0),
            ] {
                let path = format!("/incidents?q={term}&limit=1");
                let (code, results) = get(&router, &path, Some(token)).await;
                assert_eq!(code, StatusCode::OK);
                assert_eq!(results["total"], expected);
                assert!(results["incidents"].as_array().unwrap().len() <= 1);
            }
            for path in [
                "/incidents?q=a",
                "/incidents?q=%20%20",
                "/incidents?limit=1001",
                "/incidents?offset=100001",
                "/incidents?status=invalid",
                "/incidents?status=open&resolved=true",
            ] {
                assert_eq!(
                    get(&router, path, Some(token)).await.0,
                    StatusCode::UNPROCESSABLE_ENTITY
                );
            }
        }
        let other = Uuid::new_v4();
        sqlx::query("INSERT INTO monitored_domains(domain,domain_id,added_at,in_use) VALUES('paused.example',$1,clock_timestamp(),false)").bind(other).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_schedules(domain_id,generation,schedule_revision,enabled,anchor_at,interval_seconds,next_due_at) VALUES($1,1,1,true,'2030-01-01T00:00:00Z',60,'2030-01-01T00:00:00Z'),($2,1,1,false,'2029-01-01T00:00:00Z',60,'2029-01-01T00:00:00Z')").bind(did).bind(other).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) VALUES($1,'standalone','monitoring','manual',$3,'fixture','status1','example.com',$4,1,20,443,'pending'),($2,'standalone','monitoring','scheduled',$3,'fixture','status2','example.com',$4,1,20,443,'running')").bind(Uuid::new_v4()).bind(Uuid::new_v4()).bind(Uuid::nil()).bind(did).execute(&pool).await.unwrap();
        for token in &tokens {
            let (code, body) = get(&router, "/monitor/status", Some(token)).await;
            assert_eq!(code, StatusCode::OK);
            assert_eq!(body["enabled"], true);
            assert_eq!(body["active_domains"], 1);
            assert_eq!(body["pending_jobs"], 1);
            assert_eq!(body["running_jobs"], 1);
            assert_eq!(body["next_due_at"], "2030-01-01T00:00:00Z");
            assert_eq!(body["interval"], 60);
            assert_eq!(body["status_meaning"], "schedule_eligibility");
        }
        sqlx::query("UPDATE monitored_domains SET in_use=false WHERE domain_id=$1")
            .bind(did)
            .execute(&pool)
            .await
            .unwrap();
        let (_, body) = get(&router, "/monitor/status", Some(&tokens[0])).await;
        assert_eq!(body["enabled"], false);
        assert_eq!(body["active_domains"], 0);
        assert_eq!(body["next_due_at"], Value::Null);
        assert_eq!(body["pending_jobs"], 1);
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
