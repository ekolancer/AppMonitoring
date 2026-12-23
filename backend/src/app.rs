use crate::{auth::AuthService, configuration::ConfigurationService, database, error::ApiError};
use axum::{
    Json, Router,
    extract::{MatchedPath, Request, State},
    http::{HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use sqlx::PgPool;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    worker_pool: Option<PgPool>,
    pub monitoring: Arc<crate::monitoring::MonitoringService>,
    pub auth: Arc<AuthService>,
    pub configuration: Arc<ConfigurationService>,
    pub cancel: CancellationToken,
    pub requests: Arc<AtomicU64>,
    pub errors: Arc<AtomicU64>,
    pub backup_worker_running: Arc<AtomicBool>,
    pub started: Instant,
    pub active_restore_id: Option<String>,
    pub(crate) operations: Arc<crate::rate_limit::OperationLimits>,
    pub(crate) instance_epoch: Uuid,
    pub(crate) storage_forecast: Arc<std::sync::RwLock<Option<crate::storage_forecast::Forecast>>>,
    pub(crate) result_events: Arc<crate::history::ResultEvents>,
}
impl AppState {
    pub fn new(
        pool: PgPool,
        auth: Arc<AuthService>,
        configuration: Arc<ConfigurationService>,
    ) -> Self {
        Self {
            pool,
            worker_pool: None,
            monitoring: Arc::new(crate::monitoring::MonitoringService::new()),
            auth,
            configuration,
            cancel: CancellationToken::new(),
            requests: Arc::default(),
            errors: Arc::default(),
            backup_worker_running: Arc::default(),
            started: Instant::now(),
            active_restore_id: crate::netwatch_restore::active_restore_id(),
            operations: Arc::default(),
            instance_epoch: Uuid::new_v4(),
            storage_forecast: Arc::default(),
            result_events: Arc::new(crate::history::ResultEvents::new()),
        }
    }

    pub(crate) async fn is_ready(&self) -> bool {
        !self.cancel.is_cancelled()
            && tokio::time::timeout(Duration::from_secs(2), async {
                database::schema_ready(&self.pool).await
                    && self.configuration.initialize(&self.pool).await.is_ok()
            })
            .await
            .unwrap_or(false)
    }

    pub fn with_worker_pool(mut self, pool: PgPool) -> Self {
        self.worker_pool = Some(pool);
        self
    }

    pub(crate) fn pool_usage(
        &self,
    ) -> impl Iterator<Item = (&'static str, database::PoolUsage)> + '_ {
        [
            ("api", Some(&self.pool)),
            ("worker", self.worker_pool.as_ref()),
        ]
        .into_iter()
        .filter_map(|(role, pool)| pool.map(|pool| (role, database::pool_usage(pool))))
    }

    pub fn for_background(&self) -> Self {
        let mut state = self.clone();
        if let Some(pool) = state.worker_pool.take() {
            state.pool = pool;
        }
        state
    }
}
#[derive(Serialize)]
struct ErrorBody {
    code: &'static str,
    detail: &'static str,
    request_id: String,
}
fn error(status: StatusCode, code: &'static str, detail: &'static str, id: String) -> Response {
    (
        status,
        Json(ErrorBody {
            code,
            detail,
            request_id: id,
        }),
    )
        .into_response()
}
async fn boundary(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let id = Uuid::new_v4().to_string();
    request.extensions_mut().insert(id.clone());
    request.extensions_mut().insert(tokio::time::Instant::now());
    state.requests.fetch_add(1, Ordering::Relaxed);
    let started = Instant::now();
    let method = match request.method().as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PATCH",
        "DELETE" => "DELETE",
        "OPTIONS" => "OPTIONS",
        _ => "OTHER",
    };
    let route = request.extensions().get::<MatchedPath>().cloned();
    let sensitive_response =
        request.uri().path().starts_with("/auth/") || request.uri().path() == "/config";
    let span = tracing::info_span!("http_request", request_id = %id, %method);
    let mut response = if state.cancel.is_cancelled() {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "SHUTTING_DOWN",
            "Service is draining",
            id.clone(),
        )
    } else {
        use tracing::Instrument;
        next.run(request).instrument(span).await
    };
    if response.status().is_client_error() || response.status().is_server_error() {
        let status = response.status();
        let safe = response
            .extensions_mut()
            .remove::<ApiError>()
            .unwrap_or_else(|| {
                let (code, detail) = match status {
                    StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
                        ("VALIDATION_FAILED", "Request validation failed")
                    }
                    StatusCode::PAYLOAD_TOO_LARGE => {
                        ("PAYLOAD_TOO_LARGE", "Request body exceeds the limit")
                    }
                    StatusCode::UNAUTHORIZED => {
                        ("INVALID_TOKEN", "Authentication is required or invalid")
                    }
                    StatusCode::FORBIDDEN => ("FORBIDDEN", "Permission denied"),
                    StatusCode::NOT_FOUND => ("NOT_FOUND", "Resource not found"),
                    StatusCode::METHOD_NOT_ALLOWED => ("METHOD_NOT_ALLOWED", "Method not allowed"),
                    StatusCode::SERVICE_UNAVAILABLE => ("NOT_READY", "Service is not ready"),
                    _ => ("INTERNAL_ERROR", "Request failed"),
                };
                ApiError::new(status, code, detail)
            });
        let headers = response.headers().clone();
        response = error(status, safe.code, safe.detail, id.clone());
        for name in ["allow", "retry-after"] {
            if let Some(value) = headers.get(name) {
                response
                    .headers_mut()
                    .insert(axum::http::HeaderName::from_static(name), value.clone());
            }
        }
        if status == StatusCode::TOO_MANY_REQUESTS
            && !response.headers().contains_key("retry-after")
        {
            response
                .headers_mut()
                .insert("retry-after", HeaderValue::from_static("60"));
        }
        if status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert("www-authenticate", HeaderValue::from_static("Bearer"));
        }
    }
    if sensitive_response {
        response
            .headers_mut()
            .insert("cache-control", HeaderValue::from_static("no-store"));
    }
    response.headers_mut().insert(
        "x-request-id",
        HeaderValue::from_str(&id).expect("UUID is a header"),
    );
    if response.status().is_server_error() {
        state.errors.fetch_add(1, Ordering::Relaxed);
    }
    tracing::info!(event = "http_request_completed", request_id = %id, method = %method,
        route = route.as_ref().map(MatchedPath::as_str), status = response.status().as_u16(),
        elapsed_ms = started.elapsed().as_millis() as u64, "request completed");
    response
}
async fn live() -> Json<Health> {
    Json(Health { status: "live" })
}
#[derive(Serialize)]
struct Health {
    status: &'static str,
}
async fn ready(
    State(state): State<AppState>,
    axum::Extension(id): axum::Extension<String>,
) -> Response {
    if state.is_ready().await {
        Json(serde_json::json!({"status":"ready","restore_id":state.active_restore_id}))
            .into_response()
    } else {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "NOT_READY",
            "Service is not ready",
            id,
        )
    }
}
async fn method_not_allowed(axum::Extension(id): axum::Extension<String>) -> Response {
    error(
        StatusCode::METHOD_NOT_ALLOWED,
        "METHOD_NOT_ALLOWED",
        "Method not allowed",
        id,
    )
}
async fn missing(axum::Extension(id): axum::Extension<String>) -> Response {
    error(StatusCode::NOT_FOUND, "NOT_FOUND", "Route not found", id)
}
pub fn router(state: AppState) -> Router {
    Router::new()
        .merge(crate::auth::router())
        .merge(crate::configuration::router())
        .merge(crate::domains::router())
        .merge(crate::history::router())
        .merge(crate::alerts::router())
        .merge(crate::delivery_history::router())
        .merge(crate::monitoring::router())
        .merge(crate::monitor_status::router())
        .merge(crate::system_health::router())
        .merge(crate::incidents::router())
        .merge(crate::maintenance::router())
        .merge(crate::notifications::router())
        .merge(crate::analytics::router())
        .merge(crate::reports::router())
        .merge(crate::backup::router())
        .merge(crate::netwatch_restore::router())
        .merge(crate::security_scanning::router())
        .merge(crate::webshield::router())
        .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024))
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .fallback(missing)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(state.clone(), boundary))
        .with_state(state)
}
async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    let applied_revision = state.configuration.snapshot().await.revision;
    let mut body = format!(
        "# TYPE app_mon_requests_total counter\napp_mon_requests_total {}\n# TYPE app_mon_server_errors_total counter\napp_mon_server_errors_total {}\n# TYPE app_mon_uptime_seconds gauge\napp_mon_uptime_seconds {}\n# TYPE app_mon_db_connections gauge\napp_mon_db_connections {}\n# TYPE app_mon_draining gauge\napp_mon_draining {}\n# TYPE app_mon_config_applied_revision gauge\napp_mon_config_applied_revision {}\n# TYPE app_mon_active_network_probes gauge\napp_mon_active_network_probes {}\n",
        state.requests.load(Ordering::Relaxed),
        state.errors.load(Ordering::Relaxed),
        state.started.elapsed().as_secs(),
        state.pool.size() + state.worker_pool.as_ref().map_or(0, PgPool::size),
        u8::from(state.cancel.is_cancelled()),
        applied_revision,
        state.monitoring.active_probes()
    );
    body += "# TYPE app_mon_db_pool_connections gauge\n";
    for (role, pool) in state.pool_usage() {
        for (kind, count) in [
            ("open", pool.open),
            ("idle", pool.idle),
            ("in_use", pool.in_use),
            ("limit", pool.limit),
        ] {
            body += &format!(
                "app_mon_db_pool_connections{{role=\"{role}\",state=\"{kind}\"}} {count}\n"
            );
        }
    }
    body += &state.monitoring.metric_text();
    body += &crate::observation_metrics::flow_metrics();
    ([("content-type", "text/plain; version=0.0.4")], body)
}
pub fn metrics_router(state: AppState) -> Router {
    Router::new()
        .route("/metrics", get(metrics))
        .with_state(state)
}
