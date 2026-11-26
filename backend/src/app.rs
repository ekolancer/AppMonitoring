use crate::database;
use axum::{
    Json, Router,
    extract::{Request, State},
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
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cancel: CancellationToken,
    pub requests: Arc<AtomicU64>,
    pub errors: Arc<AtomicU64>,
    pub started: Instant,
}
impl AppState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            cancel: CancellationToken::new(),
            requests: Arc::default(),
            errors: Arc::default(),
            started: Instant::now(),
        }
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
    state.requests.fetch_add(1, Ordering::Relaxed);
    let started = Instant::now();
    let method = request.method().clone();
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
    response.headers_mut().insert(
        "x-request-id",
        HeaderValue::from_str(&id).expect("UUID is a header"),
    );
    if response.status().is_server_error() {
        state.errors.fetch_add(1, Ordering::Relaxed);
    }
    tracing::info!(request_id = %id, method = %method, status = response.status().as_u16(), elapsed_ms = started.elapsed().as_millis() as u64, "request completed");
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
    let ready = !state.cancel.is_cancelled()
        && tokio::time::timeout(Duration::from_secs(2), database::schema_ready(&state.pool))
            .await
            .unwrap_or(false);
    if ready {
        Json(Health { status: "ready" }).into_response()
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
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .fallback(missing)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(state.clone(), boundary))
        .with_state(state)
}
async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    let body = format!(
        "# TYPE app_mon_requests_total counter\napp_mon_requests_total {}\n# TYPE app_mon_server_errors_total counter\napp_mon_server_errors_total {}\n# TYPE app_mon_uptime_seconds gauge\napp_mon_uptime_seconds {}\n# TYPE app_mon_db_connections gauge\napp_mon_db_connections {}\n# TYPE app_mon_draining gauge\napp_mon_draining {}\n",
        state.requests.load(Ordering::Relaxed),
        state.errors.load(Ordering::Relaxed),
        state.started.elapsed().as_secs(),
        state.pool.size(),
        u8::from(state.cancel.is_cancelled())
    );
    ([("content-type", "text/plain; version=0.0.4")], body)
}
pub fn metrics_router(state: AppState) -> Router {
    Router::new()
        .route("/metrics", get(metrics))
        .with_state(state)
}
