use crate::{app::AppState, error::ApiError};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, FromRequestParts, Path, State},
    http::{StatusCode, request::Parts},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use jsonwebtoken::{
    Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, decode_header, encode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use std::{
    collections::{BTreeMap, HashMap},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

const USER_WRITE_LOCK: i64 = 0x41555448;
const DUMMY_BCRYPT: &str = "$2b$12$LQv3c1yqBWVHxkd0LHAkCOYFfnY9lu.QvxI97Yv.hLaSMYfGJl5lG";
const RATE_WINDOW: Duration = Duration::from_secs(60);
const RATE_KEYS: usize = 1024;

pub struct AuthOptions {
    pub signing_keys: BTreeMap<String, Vec<u8>>,
    pub active_kid: String,
    pub issuer: String,
    pub audience: String,
    pub argon2_enabled: bool,
    pub ttl_seconds: u64,
}
pub struct AuthService {
    options: AuthOptions,
    hash_workers: Arc<Semaphore>,
    limiter: Mutex<LoginLimiter>,
}
#[derive(Default)]
struct LoginLimiter {
    ips: HashMap<IpAddr, IpBucket>,
    users: HashMap<String, UserBucket>,
}
struct IpBucket {
    start: Instant,
    count: u16,
}
struct UserBucket {
    start: Instant,
    failures: u16,
    inflight: u16,
}
impl LoginLimiter {
    fn admit(&mut self, ip: IpAddr, username: &str, now: Instant) -> bool {
        self.ips
            .retain(|_, b| now.duration_since(b.start) < RATE_WINDOW);
        self.users
            .retain(|_, b| now.duration_since(b.start) < RATE_WINDOW || b.inflight > 0);
        if (!self.ips.contains_key(&ip) && self.ips.len() >= RATE_KEYS)
            || (!self.users.contains_key(username) && self.users.len() >= RATE_KEYS)
        {
            return false;
        }
        let ip = self.ips.entry(ip).or_insert(IpBucket {
            start: now,
            count: 0,
        });
        if ip.count >= 10 {
            return false;
        }
        ip.count += 1;
        let user = self.users.entry(username.to_owned()).or_insert(UserBucket {
            start: now,
            failures: 0,
            inflight: 0,
        });
        if now.duration_since(user.start) >= RATE_WINDOW && user.inflight == 0 {
            user.start = now;
            user.failures = 0;
        }
        if user.failures + user.inflight >= 5 {
            return false;
        }
        user.inflight += 1;
        true
    }
    fn finish(&mut self, username: &str, failure: bool) {
        if let Some(user) = self.users.get_mut(username) {
            user.inflight = user.inflight.saturating_sub(1);
            if failure {
                user.failures += 1;
            }
        }
    }
}
struct LoginAttempt {
    auth: Arc<AuthService>,
    username: String,
    failure: bool,
}
impl Drop for LoginAttempt {
    fn drop(&mut self) {
        if let Ok(mut limiter) = self.auth.limiter.lock() {
            limiter.finish(&self.username, self.failure);
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Claims {
    sub: String,
    user_id: uuid::Uuid,
    role: String,
    auth_revision: i64,
    #[serde(default)]
    mfa_verified: bool,
    exp: u64,
    iat: u64,
    iss: String,
    aud: String,
}
impl AuthService {
    pub fn new(options: AuthOptions) -> Result<Self, &'static str> {
        if options.signing_keys.is_empty()
            || options.signing_keys.len() > 4
            || !options.signing_keys.contains_key(&options.active_kid)
            || options.signing_keys.iter().any(|(kid, key)| {
                kid.is_empty() || kid.len() > 64 || key.len() < 32 || key.len() > 128
            })
            || options.issuer.is_empty()
            || options.issuer.len() > 255
            || options.audience.is_empty()
            || options.audience.len() > 255
            || !(60..=3600).contains(&options.ttl_seconds)
        {
            return Err("Invalid authentication configuration");
        }
        Ok(Self {
            options,
            hash_workers: Arc::new(Semaphore::new(2)),
            limiter: Mutex::new(LoginLimiter::default()),
        })
    }
    /// Issue a session after all required factors have been verified by the caller.
    pub fn issue_token(
        &self,
        username: &str,
        user_id: uuid::Uuid,
        role: &str,
        revision: i64,
    ) -> Result<String, ApiError> {
        let now = Utc::now().timestamp().max(0) as u64;
        let claims = Claims {
            sub: username.to_owned(),
            user_id,
            role: role.to_owned(),
            auth_revision: revision,
            mfa_verified: role == "admin",
            exp: now + self.options.ttl_seconds,
            iat: now,
            iss: self.options.issuer.clone(),
            aud: self.options.audience.clone(),
        };
        self.sign(&claims)
    }
    fn sign(&self, claims: &Claims) -> Result<String, ApiError> {
        let mut header = Header::new(Algorithm::HS256);
        header.kid = Some(self.options.active_kid.clone());
        let key = self
            .options
            .signing_keys
            .get(&self.options.active_kid)
            .ok_or_else(ApiError::unauthorized)?;
        encode(&header, claims, &EncodingKey::from_secret(key)).map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "TOKEN_CREATION_FAILED",
                "Authentication could not complete",
            )
        })
    }
    fn decode(&self, token: &str) -> Result<Claims, ApiError> {
        if token.len() > 4096 {
            return Err(ApiError::unauthorized());
        }
        let header = decode_header(token).map_err(|_| ApiError::unauthorized())?;
        if header.alg != Algorithm::HS256 {
            return Err(ApiError::unauthorized());
        }
        let key = header
            .kid
            .and_then(|kid| self.options.signing_keys.get(&kid))
            .ok_or_else(ApiError::unauthorized)?;
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 30;
        validation.set_issuer(&[&self.options.issuer]);
        validation.set_audience(&[&self.options.audience]);
        validation.set_required_spec_claims(&["sub", "exp", "iat", "iss", "aud"]);
        let claims = decode::<Claims>(token, &DecodingKey::from_secret(key), &validation)
            .map_err(|_| ApiError::unauthorized())?
            .claims;
        let now = Utc::now().timestamp().max(0) as u64;
        if claims.iat > now + 30
            || claims.exp <= claims.iat
            || claims.exp - claims.iat > 3600
            || claims.auth_revision < 1
            || !valid_username(&claims.sub)
            || !valid_role(&claims.role)
        {
            return Err(ApiError::unauthorized());
        }
        Ok(claims)
    }
    pub async fn hash_password(&self, password: String) -> Result<String, ApiError> {
        validate_new_password(&password, self.options.argon2_enabled)?;
        let permit = self
            .hash_workers
            .clone()
            .try_acquire_owned()
            .map_err(|_| hash_busy())?;
        let argon2 = self.options.argon2_enabled;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            if argon2 {
                let salt = SaltString::generate(&mut OsRng);
                Argon2::default()
                    .hash_password(password.as_bytes(), &salt)
                    .map(|hash| hash.to_string())
                    .map_err(|_| hash_busy())
            } else {
                bcrypt::non_truncating_hash(password, 12).map_err(|_| hash_busy())
            }
        })
        .await
        .map_err(|_| hash_busy())?
    }
    async fn verify_password(&self, password: String, hash: String) -> Result<bool, ApiError> {
        let permit = self
            .hash_workers
            .clone()
            .try_acquire_owned()
            .map_err(|_| hash_busy())?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            if hash.starts_with("$2") {
                if password.len() > 72 {
                    return false;
                }
                let cost = hash.split('$').nth(2).and_then(|v| v.parse::<u32>().ok());
                if !cost.is_some_and(|cost| (4..=14).contains(&cost)) {
                    return false;
                }
                bcrypt::verify(password, &hash).unwrap_or(false)
            } else if hash.starts_with("$argon2id$") {
                let Ok(hash) = PasswordHash::new(&hash) else {
                    return false;
                };
                if !bounded_argon2(&hash) {
                    return false;
                }
                Argon2::default()
                    .verify_password(password.as_bytes(), &hash)
                    .is_ok()
            } else {
                false
            }
        })
        .await
        .map_err(|_| hash_busy())
    }
}
fn bounded_argon2(hash: &PasswordHash<'_>) -> bool {
    let parameters = hash.params.as_str();
    let mut seen = 0;
    for part in parameters.split(',') {
        let Some((key, value)) = part.split_once('=') else {
            return false;
        };
        let Ok(value) = value.parse::<u32>() else {
            return false;
        };
        match key {
            "m" if (8..=65536).contains(&value) => seen |= 1,
            "t" if (1..=4).contains(&value) => seen |= 2,
            "p" if (1..=2).contains(&value) => seen |= 4,
            _ => return false,
        }
    }
    seen == 7
}
fn hash_busy() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "AUTH_BUSY",
        "Authentication workers are busy",
    )
}
fn valid_role(role: &str) -> bool {
    matches!(role, "admin" | "user")
}
pub(crate) fn valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.chars().count() <= 100
        && username.trim() == username
        && !username.chars().any(char::is_control)
}
fn validate_new_password(password: &str, argon2: bool) -> Result<(), ApiError> {
    if password.len() < 12
        || password.len() > if argon2 { 1024 } else { 72 }
        || password.contains('\0')
    {
        return Err(ApiError::validation());
    }
    Ok(())
}
#[derive(Clone)]
pub struct Principal {
    pub user_id: uuid::Uuid,
    pub username: String,
    pub role: String,
    pub auth_revision: i64,
}
impl Principal {
    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.role == "admin" {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
}
pub(crate) fn bearer_token(headers: &axum::http::HeaderMap) -> Result<&str, ApiError> {
    headers
        .get("authorization")
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.strip_prefix("Bearer "))
        .filter(|token| !token.is_empty())
        .ok_or_else(ApiError::unauthorized)
}

impl Principal {
    pub(crate) async fn authenticate(state: &AppState, token: &str) -> Result<Self, ApiError> {
        let claims = state.auth.decode(token)?;
        if claims.role == "admin" && !claims.mfa_verified {
            return Err(ApiError::unauthorized());
        }
        let user = sqlx::query_as::<_, UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users WHERE username=$1")
            .bind(&claims.sub).fetch_optional(&state.pool).await.map_err(|_| ApiError::storage())?.ok_or_else(ApiError::unauthorized)?;
        if !user.is_active
            || user.user_id != claims.user_id
            || user.auth_revision != claims.auth_revision
            || user.role != claims.role
            || !valid_role(&user.role)
        {
            return Err(ApiError::unauthorized());
        }
        Ok(Self {
            user_id: user.user_id,
            username: user.username,
            role: user.role,
            auth_revision: user.auth_revision,
        })
    }
}

impl FromRequestParts<AppState> for Principal {
    type Rejection = ApiError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Self::authenticate(state, bearer_token(&parts.headers)?).await
    }
}
#[derive(FromRow)]
struct UserRow {
    username: String,
    user_id: uuid::Uuid,
    password_hash: String,
    role: String,
    is_active: bool,
    created_at: Option<DateTime<Utc>>,
    auth_revision: i64,
}
#[derive(Serialize)]
struct UserPublic {
    username: String,
    role: String,
    is_active: bool,
    created_at: Option<DateTime<Utc>>,
}
impl From<UserRow> for UserPublic {
    fn from(row: UserRow) -> Self {
        Self {
            username: row.username,
            role: row.role,
            is_active: row.is_active,
            created_at: row.created_at,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginRequest {
    username: String,
    password: String,
    mfa_code: Option<String>,
}
#[derive(Serialize)]
struct LoginResponse {
    access_token: String,
    token_type: &'static str,
    username: String,
    role: String,
    expires_in: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recovery_codes: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserCreate {
    username: String,
    password: String,
    #[serde(default = "default_role")]
    role: String,
}
fn default_role() -> String {
    "user".into()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserUpdate {
    #[serde(default, deserialize_with = "non_null_optional")]
    password: Option<String>,
    #[serde(default, deserialize_with = "non_null_optional")]
    role: Option<String>,
    #[serde(default, deserialize_with = "non_null_optional")]
    is_active: Option<bool>,
}

fn non_null_optional<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

async fn login(
    State(state): State<AppState>,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    if !valid_username(&input.username) || input.password.is_empty() || input.password.len() > 1024
    {
        return Err(ApiError::unauthorized());
    }
    let ip = ip
        .map(|v| v.0.0.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    {
        let mut limiter = state.auth.limiter.lock().map_err(|_| hash_busy())?;
        if !limiter.admit(ip, &input.username, Instant::now()) {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                "Too many login attempts",
            ));
        }
    }
    let mut attempt = LoginAttempt {
        auth: state.auth.clone(),
        username: input.username.clone(),
        failure: false,
    };
    let outcome = login_accepted(&state, &input).await;
    attempt.failure = matches!(&outcome, Ok(None))
        || matches!(&outcome, Err(error) if error.code == "MFA_CODE_INVALID");
    drop(attempt);
    match outcome? {
        Some(response) => Ok(Json(response)),
        None => Err(ApiError::unauthorized()),
    }
}
async fn login_accepted(
    state: &AppState,
    input: &LoginRequest,
) -> Result<Option<LoginResponse>, ApiError> {
    let user = sqlx::query_as::<_, UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users WHERE username=$1")
        .bind(&input.username).fetch_optional(&state.pool).await.map_err(|_| ApiError::storage())?;
    let hash = user
        .as_ref()
        .map(|u| u.password_hash.clone())
        .unwrap_or_else(|| DUMMY_BCRYPT.to_owned());
    let valid = state
        .auth
        .verify_password(input.password.clone(), hash)
        .await?;
    let Some(user) = user.filter(|u| valid && u.is_active && valid_role(&u.role)) else {
        return Ok(None);
    };
    let rehash = state.auth.options.argon2_enabled && user.password_hash.starts_with("$2");
    let hash = if rehash {
        Some(state.auth.hash_password(input.password.clone()).await?)
    } else {
        None
    };
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    // A credential/role change during hashing must not mint a token for the stale row.
    let updated = sqlx::query("UPDATE users SET last_login_at=now(), password_hash=COALESCE($1,password_hash) WHERE username=$2 AND auth_revision=$3 AND password_hash=$4 AND is_active=true AND role=$5 AND user_id=$6")
        .bind(hash).bind(&user.username).bind(user.auth_revision).bind(&user.password_hash).bind(&user.role)
        .bind(user.user_id)
        .execute(&mut *tx).await.map_err(|_| ApiError::storage())?;
    if updated.rows_affected() != 1 {
        return Ok(None);
    }
    let factor = if user.role == "admin" {
        Some(
            crate::admin_mfa::verify(
                &mut tx,
                &state.configuration,
                user.user_id,
                input.mfa_code.as_deref(),
            )
            .await?,
        )
    } else {
        None
    };
    crate::audit::record(
        &mut tx,
        &user.username,
        "auth.login",
        &user.username,
        &json!({"factor":factor.as_ref().map(|factor| factor.method).unwrap_or("password")}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Some(LoginResponse {
        access_token: state.auth.issue_token(
            &user.username,
            user.user_id,
            &user.role,
            user.auth_revision,
        )?,
        token_type: "bearer",
        username: user.username,
        role: user.role,
        expires_in: state.auth.options.ttl_seconds,
        recovery_codes: factor
            .map(|factor| factor.recovery_codes)
            .unwrap_or_default(),
    }))
}
async fn me(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<Json<UserPublic>, ApiError> {
    let row = sqlx::query_as::<_, UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users WHERE username=$1")
        .bind(principal.username).fetch_optional(&state.pool).await.map_err(|_| ApiError::storage())?.ok_or_else(ApiError::unauthorized)?;
    Ok(Json(row.into()))
}
async fn list_users(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<Json<Vec<UserPublic>>, ApiError> {
    principal.require_admin()?;
    let rows = sqlx::query_as::<_, UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users ORDER BY username LIMIT 1001")
        .fetch_all(&state.pool).await.map_err(|_| ApiError::storage())?;
    if rows.len() > 1000 {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "RESULT_LIMIT_EXCEEDED",
            "User list exceeds supported limit",
        ));
    }
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}
async fn create_user(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<UserCreate>,
) -> Result<Json<UserPublic>, ApiError> {
    principal.require_admin()?;
    if !valid_username(&input.username) || !valid_role(&input.role) {
        return Err(ApiError::validation());
    }
    let hash = state.auth.hash_password(input.password).await?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    lock_users(&mut tx).await?;
    revalidate_actor(&mut tx, &principal).await?;
    let row=sqlx::query_as::<_,UserRow>("INSERT INTO users(username,password_hash,role,is_active,created_at,auth_revision) VALUES($1,$2,$3,true,now(),1) ON CONFLICT DO NOTHING RETURNING username,user_id,password_hash,role,is_active,created_at,auth_revision")
        .bind(&input.username).bind(hash).bind(&input.role).fetch_optional(&mut *tx).await.map_err(|_| ApiError::storage())?.ok_or_else(|| ApiError::conflict("USERNAME_EXISTS","Username already exists"))?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.user_create",
        &input.username,
        &json!({"role":input.role}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(row.into()))
}
async fn update_user(
    State(state): State<AppState>,
    principal: Principal,
    Path(username): Path<String>,
    Json(input): Json<UserUpdate>,
) -> Result<Json<UserPublic>, ApiError> {
    principal.require_admin()?;
    if input.role.as_ref().is_some_and(|r| !valid_role(r)) {
        return Err(ApiError::validation());
    }
    let hash = match input.password {
        Some(p) => Some(state.auth.hash_password(p).await?),
        None => None,
    };
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    lock_users(&mut tx).await?;
    revalidate_actor(&mut tx, &principal).await?;
    let old=sqlx::query_as::<_,UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users WHERE username=$1 FOR UPDATE")
        .bind(&username).fetch_optional(&mut *tx).await.map_err(|_| ApiError::storage())?.ok_or_else(ApiError::not_found)?;
    let role = input.role.unwrap_or_else(|| old.role.clone());
    let active = input.is_active.unwrap_or(old.is_active);
    if old.role == "admin" && old.is_active && (role != "admin" || !active) {
        protect_last_admin(&mut tx).await?;
    }
    let changed = hash.is_some() || old.role != role || old.is_active != active;
    let row=sqlx::query_as::<_,UserRow>("UPDATE users SET password_hash=COALESCE($1,password_hash),role=$2,is_active=$3,auth_revision=auth_revision+$4 WHERE username=$5 RETURNING username,user_id,password_hash,role,is_active,created_at,auth_revision")
        .bind(hash).bind(&role).bind(active).bind(i64::from(changed)).bind(&username).fetch_one(&mut *tx).await.map_err(|_| ApiError::storage())?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.user_update",
        &username,
        &json!({"role":role,"is_active":active,"revision":row.auth_revision}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(row.into()))
}
async fn delete_user(
    State(state): State<AppState>,
    principal: Principal,
    Path(username): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    principal.require_admin()?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    lock_users(&mut tx).await?;
    revalidate_actor(&mut tx, &principal).await?;
    let old=sqlx::query_as::<_,UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users WHERE username=$1 FOR UPDATE")
        .bind(&username).fetch_optional(&mut *tx).await.map_err(|_| ApiError::storage())?.ok_or_else(ApiError::not_found)?;
    if old.role == "admin" && old.is_active {
        protect_last_admin(&mut tx).await?;
    }
    sqlx::query("DELETE FROM users WHERE username=$1")
        .bind(&username)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.user_delete",
        &username,
        &json!({}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"deleted":username})))
}
async fn revalidate_actor(
    connection: &mut sqlx::PgConnection,
    principal: &Principal,
) -> Result<(), ApiError> {
    let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username=$1 AND user_id=$2 AND auth_revision=$3 AND role='admin' AND is_active=true)")
        .bind(&principal.username).bind(principal.user_id).bind(principal.auth_revision)
        .fetch_one(connection).await.map_err(|_| ApiError::storage())?;
    if !valid {
        return Err(ApiError::unauthorized());
    }
    Ok(())
}
async fn lock_users(connection: &mut sqlx::PgConnection) -> Result<(), ApiError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(USER_WRITE_LOCK)
        .execute(connection)
        .await
        .map_err(|_| ApiError::storage())?;
    Ok(())
}
async fn protect_last_admin(connection: &mut sqlx::PgConnection) -> Result<(), ApiError> {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE role='admin' AND is_active=true")
            .fetch_one(connection)
            .await
            .map_err(|_| ApiError::storage())?;
    if count <= 1 {
        return Err(ApiError::conflict(
            "LAST_ADMIN_REQUIRED",
            "At least one active administrator is required",
        ));
    }
    Ok(())
}
pub async fn bootstrap(
    pool: &PgPool,
    auth: &AuthService,
    username: &str,
    password: String,
) -> Result<(), ApiError> {
    if !valid_username(username) {
        return Err(ApiError::validation());
    }
    let hash = auth.hash_password(password).await?;
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    lock_users(&mut tx).await?;
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE role='admin' AND is_active=true")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    if count > 0 {
        return Err(ApiError::conflict(
            "ADMIN_ALREADY_EXISTS",
            "Bootstrap is only permitted before an active administrator exists",
        ));
    }
    let inserted=sqlx::query("INSERT INTO users(username,password_hash,role,is_active,created_at,auth_revision) VALUES($1,$2,'admin',true,now(),1) ON CONFLICT DO NOTHING")
        .bind(username).bind(hash).execute(&mut *tx).await.map_err(|_| ApiError::storage())?;
    if inserted.rows_affected() != 1 {
        return Err(ApiError::conflict(
            "USERNAME_EXISTS",
            "Username already exists",
        ));
    }
    crate::audit::record(&mut tx, "bootstrap", "auth.bootstrap", username, &json!({})).await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(())
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/me", get(me))
        .route("/auth/users", get(list_users).post(create_user))
        .route(
            "/auth/users/{username}",
            axum::routing::put(update_user).delete(delete_user),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options() -> AuthOptions {
        AuthOptions {
            signing_keys: BTreeMap::from([
                ("current".into(), vec![41; 32]),
                ("previous".into(), vec![42; 32]),
            ]),
            active_kid: "current".into(),
            issuer: "app-mon-tests".into(),
            audience: "dashboard".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        }
    }
    fn claims() -> Claims {
        let now = Utc::now().timestamp() as u64;
        Claims {
            sub: "alice".into(),
            user_id: uuid::Uuid::new_v4(),
            role: "admin".into(),
            auth_revision: 1,
            mfa_verified: true,
            exp: now + 3600,
            iat: now,
            iss: "app-mon-tests".into(),
            aud: "dashboard".into(),
        }
    }
    #[test]
    fn jwt_validates_signature_algorithm_issuer_audience_time_and_key_rotation() {
        let auth = AuthService::new(options()).unwrap();
        let value = claims();
        assert_eq!(
            auth.decode(&auth.sign(&value).unwrap()).unwrap().sub,
            "alice"
        );
        let mut expired = value.clone();
        expired.iat -= 4000;
        expired.exp -= 4000;
        assert!(auth.decode(&auth.sign(&expired).unwrap()).is_err());
        let mut wrong_issuer = value.clone();
        wrong_issuer.iss = "other".into();
        assert!(auth.decode(&auth.sign(&wrong_issuer).unwrap()).is_err());
        let mut wrong_audience = value.clone();
        wrong_audience.aud = "other".into();
        assert!(auth.decode(&auth.sign(&wrong_audience).unwrap()).is_err());
        let mut future = value.clone();
        future.iat += 60;
        future.exp += 60;
        assert!(auth.decode(&auth.sign(&future).unwrap()).is_err());
        let mut header = Header::new(Algorithm::HS256);
        header.kid = Some("previous".into());
        let token = encode(&header, &value, &EncodingKey::from_secret(&[42; 32])).unwrap();
        assert!(auth.decode(&token).is_ok());
        let mut retired = options();
        retired.signing_keys.remove("previous");
        assert!(AuthService::new(retired).unwrap().decode(&token).is_err());
        header.alg = Algorithm::HS384;
        let token = encode(&header, &value, &EncodingKey::from_secret(&[42; 32])).unwrap();
        assert!(auth.decode(&token).is_err());
        header.alg = Algorithm::HS256;
        header.kid = Some("unknown".into());
        let token = encode(&header, &value, &EncodingKey::from_secret(&[42; 32])).unwrap();
        assert!(auth.decode(&token).is_err());
        let mut current = Header::new(Algorithm::HS256);
        current.kid = Some("current".into());
        let forged = encode(&current, &value, &EncodingKey::from_secret(&[99; 32])).unwrap();
        assert!(auth.decode(&forged).is_err());
        assert!(auth.decode("malformed").is_err());
        assert!(
            auth.decode(
                &encode(
                    &Header::new(Algorithm::HS256),
                    &value,
                    &EncodingKey::from_secret(&[41; 32])
                )
                .unwrap()
            )
            .is_err()
        );
    }
    #[test]
    fn signing_configuration_has_no_weak_fallback() {
        let mut weak = options();
        weak.signing_keys.get_mut("current").unwrap().truncate(12);
        assert!(AuthService::new(weak).is_err());
        let mut bad = options();
        bad.active_kid = "missing".into();
        assert!(AuthService::new(bad).is_err());
        let mut bad = options();
        bad.ttl_seconds = 7200;
        assert!(AuthService::new(bad).is_err());
    }
    #[test]
    fn rate_limits_are_bounded_and_expire_without_permanent_user_lock() {
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let now = Instant::now();
        let mut limiter = LoginLimiter::default();
        for _ in 0..5 {
            assert!(limiter.admit(ip, "alice", now));
            limiter.finish("alice", true);
        }
        assert!(!limiter.admit(ip, "alice", now));
        assert!(limiter.admit(ip, "alice", now + Duration::from_secs(61)));
        limiter.finish("alice", false);
        for n in 0..9 {
            let user = format!("user{n}");
            assert!(limiter.admit(ip, &user, now + Duration::from_secs(61)));
            limiter.finish(&user, false);
        }
        assert!(!limiter.admit(ip, "another", now + Duration::from_secs(61)));
        let mut limiter = LoginLimiter::default();
        for n in 0..RATE_KEYS {
            let user = format!("user{n}");
            let ip = IpAddr::V4(Ipv4Addr::from(n as u32));
            assert!(limiter.admit(ip, &user, now));
            limiter.finish(&user, false);
        }
        assert!(!limiter.admit(IpAddr::V4(Ipv4Addr::BROADCAST), "overflow", now));
        assert!(limiter.ips.len() <= RATE_KEYS && limiter.users.len() <= RATE_KEYS);
    }
    #[test]
    fn abandoned_login_reservation_is_released() {
        let auth = Arc::new(AuthService::new(options()).unwrap());
        let now = Instant::now();
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert!(auth.limiter.lock().unwrap().admit(ip, "alice", now));
        {
            let _attempt = LoginAttempt {
                auth: auth.clone(),
                username: "alice".into(),
                failure: false,
            };
        }
        assert_eq!(auth.limiter.lock().unwrap().users["alice"].inflight, 0);
    }
    #[tokio::test]
    async fn python_bcrypt_fixture_is_verified_and_new_hashes_stay_rollback_compatible() {
        let auth = AuthService::new(options()).unwrap();
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/legacy-bcrypt.json")).unwrap();
        let password = fixture["password"].as_str().unwrap().to_owned();
        let hash = fixture["password_hash"].as_str().unwrap().to_owned();
        assert!(
            auth.verify_password(password.clone(), hash.clone())
                .await
                .unwrap()
        );
        assert!(
            !auth
                .verify_password("wrong-password".into(), hash)
                .await
                .unwrap()
        );
        let new_hash = auth.hash_password(password.clone()).await.unwrap();
        assert!(new_hash.starts_with("$2b$"));
        assert!(bcrypt::verify(password, &new_hash).unwrap());
        assert!(auth.hash_password("x".repeat(73)).await.is_err());
        assert!(auth.hash_password("é".repeat(37)).await.is_err());
    }
    #[tokio::test]
    async fn argon2_is_explicit_and_hash_workers_are_bounded() {
        let mut config = options();
        config.argon2_enabled = true;
        let auth = AuthService::new(config).unwrap();
        let hash = auth
            .hash_password("a-longer-fixture-password".into())
            .await
            .unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(
            auth.verify_password("a-longer-fixture-password".into(), hash)
                .await
                .unwrap()
        );
        let first = auth.hash_workers.clone().acquire_owned().await.unwrap();
        let second = auth.hash_workers.clone().acquire_owned().await.unwrap();
        assert!(
            auth.hash_password("a-longer-fixture-password".into())
                .await
                .is_err()
        );
        drop((first, second));
    }
}
