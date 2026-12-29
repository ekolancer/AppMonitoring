use crate::{app::AppState, error::ApiError};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, FromRequestParts, Path, State},
    http::{HeaderMap, StatusCode, request::Parts},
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
    peer_budget: Option<u16>,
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
        if ip.count >= self.peer_budget.unwrap_or(10) {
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
    #[serde(default)]
    sid: Option<uuid::Uuid>,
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
    pub fn with_login_peer_budget(mut self, budget: u16) -> Result<Self, &'static str> {
        if !(10..=120).contains(&budget) {
            return Err("APPMON_LOGIN_PEER_BUDGET must be between 10 and 120");
        }
        self.limiter
            .get_mut()
            .expect("new limiter has no callers")
            .peer_budget = Some(budget);
        Ok(self)
    }
    /// Issue a session after all required factors have been verified by the caller.
    pub fn issue_token(
        &self,
        username: &str,
        user_id: uuid::Uuid,
        role: &str,
        revision: i64,
    ) -> Result<String, ApiError> {
        self.sign(&self.session_claims(username, user_id, role, revision, None))
    }
    fn session_claims(
        &self,
        username: &str,
        user_id: uuid::Uuid,
        role: &str,
        revision: i64,
        sid: Option<uuid::Uuid>,
    ) -> Claims {
        let now = Utc::now().timestamp().max(0) as u64;
        Claims {
            sub: username.to_owned(),
            user_id,
            role: role.to_owned(),
            auth_revision: revision,
            mfa_verified: role == "admin",
            sid,
            exp: now + self.options.ttl_seconds,
            iat: now,
            iss: self.options.issuer.clone(),
            aud: self.options.audience.clone(),
        }
    }
    fn sign(&self, claims: &Claims) -> Result<String, ApiError> {
        let mut header = Header::new(Algorithm::HS256);
        header.kid = Some(self.options.active_kid.clone());
        let key = self
            .options
            .signing_keys
            .get(&self.options.active_kid)
            .ok_or_else(ApiError::unauthorized)?;
        EncodingKey::from_secret(key)
            .and_then(|key| encode(&header, claims, &key))
            .map_err(|_| {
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
        let claims = DecodingKey::from_secret(key)
            .and_then(|key| decode::<Claims>(token, &key, &validation))
            .map_err(|_| ApiError::unauthorized())?
            .claims;
        let now = Utc::now().timestamp().max(0) as u64;
        if claims.exp <= now
            || claims.iat > now + 30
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
/// Stored and API roles shared with NetWatch. Operator is the product label for "user".
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccountRole {
    Administrator,
    Operator,
}

impl AccountRole {
    pub(crate) fn parse(role: &str) -> Option<Self> {
        match role {
            "admin" => Some(Self::Administrator),
            "user" => Some(Self::Operator),
            _ => None,
        }
    }
}

fn valid_role(role: &str) -> bool {
    AccountRole::parse(role).is_some()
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
    pub session_id: Option<uuid::Uuid>,
}
impl Principal {
    pub(crate) fn is_admin(&self) -> bool {
        AccountRole::parse(&self.role) == Some(AccountRole::Administrator)
    }

    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.is_admin() {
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
        if claims.role == "admin" && claims.sid.is_none() && !claims.mfa_verified {
            return Err(ApiError::unauthorized());
        }
        let valid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users u WHERE u.username=$1 AND u.user_id=$2
             AND u.auth_revision=$3 AND u.role=$4 AND u.is_active
             AND ($6 OR NOT EXISTS(SELECT 1 FROM admin_mfa WHERE user_id=u.user_id))
             AND ($5::uuid IS NULL OR EXISTS(
                 SELECT 1 FROM auth_sessions s WHERE s.id=$5 AND s.user_id=u.user_id
                 AND s.auth_revision=u.auth_revision AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp()
             )))",
        )
        .bind(&claims.sub).bind(claims.user_id).bind(claims.auth_revision).bind(&claims.role).bind(claims.sid).bind(claims.mfa_verified)
        .fetch_one(&state.pool).await.map_err(ApiError::storage_from)?;
        if !valid {
            return Err(ApiError::unauthorized());
        }
        Ok(Self {
            user_id: claims.user_id,
            username: claims.sub,
            role: claims.role,
            auth_revision: claims.auth_revision,
            session_id: claims.sid,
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
    mfa_enabled: bool,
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
    headers: HeaderMap,
    Json(input): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    if !valid_username(&input.username) || input.password.is_empty() || input.password.len() > 1024
    {
        return Err(ApiError::unauthorized());
    }
    let mut attempt = admit_attempt(&state.auth, &input.username, ip)?;
    let user_agent = headers
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect::<String>();
    let outcome = login_accepted(&state, &input, &user_agent).await;
    attempt.failure = matches!(&outcome, Ok(None))
        || matches!(&outcome, Err(error) if error.code == "MFA_CODE_INVALID");
    drop(attempt);
    match outcome? {
        Some(response) => Ok(Json(response)),
        None => Err(ApiError::unauthorized()),
    }
}
fn admit_attempt(
    auth: &Arc<AuthService>,
    username: &str,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
) -> Result<LoginAttempt, ApiError> {
    let ip = ip
        .map(|v| crate::network::normalize_ip(v.0.0.ip()))
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    {
        let mut limiter = auth.limiter.lock().map_err(|_| hash_busy())?;
        if !limiter.admit(ip, username, Instant::now()) {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                "Too many login attempts",
            ));
        }
    }
    Ok(LoginAttempt {
        auth: auth.clone(),
        username: username.to_owned(),
        failure: false,
    })
}

async fn login_accepted(
    state: &AppState,
    input: &LoginRequest,
    user_agent: &str,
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
    let factor = if crate::admin_mfa::configured(&mut tx, user.user_id).await? {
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
    let sid = uuid::Uuid::new_v4();
    let mut claims = state.auth.session_claims(
        &user.username,
        user.user_id,
        &user.role,
        user.auth_revision,
        Some(sid),
    );
    claims.mfa_verified = factor.is_some();
    let access_token = state.auth.sign(&claims)?;
    sqlx::query("INSERT INTO auth_sessions(id,user_id,auth_revision,signed_in_at,expires_at,user_agent,factor)
                 VALUES($1,$2,$3,to_timestamp($4),to_timestamp($5),$6,$7)")
        .bind(sid).bind(user.user_id).bind(user.auth_revision).bind(claims.iat as f64).bind(claims.exp as f64)
        .bind(user_agent).bind(factor.as_ref().map(|value| value.method).unwrap_or("password"))
        .execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    sqlx::query(
        "DELETE FROM auth_sessions WHERE user_id=$1 AND signed_in_at < now() - interval '30 days'",
    )
    .bind(user.user_id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Some(LoginResponse {
        mfa_enabled: factor.is_some(),
        access_token,
        token_type: "bearer",
        username: user.username,
        role: user.role,
        expires_in: state.auth.options.ttl_seconds,
        recovery_codes: factor
            .map(|factor| factor.recovery_codes)
            .unwrap_or_default(),
    }))
}
#[derive(FromRow, Serialize)]
struct SessionView {
    id: uuid::Uuid,
    signed_in_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    user_agent: String,
    factor: String,
    #[serde(rename = "current")]
    is_current: bool,
    active: bool,
}

async fn sessions(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let rows = sqlx::query_as::<_, SessionView>(
        "SELECT id,signed_in_at,expires_at,user_agent,factor,
                COALESCE(id=$3,false) AS is_current,
                auth_revision=$2 AND revoked_at IS NULL AND expires_at>now() AS active
           FROM auth_sessions WHERE user_id=$1 AND signed_in_at >= now() - interval '30 days'
           ORDER BY signed_in_at DESC, id LIMIT 50",
    )
    .bind(principal.user_id)
    .bind(principal.auth_revision)
    .bind(principal.session_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let active = sqlx::query_as::<_, SessionView>(
        "SELECT id,signed_in_at,expires_at,user_agent,factor,
                COALESCE(id=$3,false) AS is_current, true AS active
           FROM auth_sessions WHERE user_id=$1 AND auth_revision=$2
           AND revoked_at IS NULL AND expires_at>now()
           ORDER BY is_current DESC, signed_in_at DESC, id",
    )
    .bind(principal.user_id)
    .bind(principal.auth_revision)
    .bind(principal.session_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let enabled = crate::admin_mfa::configured(&mut tx, principal.user_id).await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(
        json!({"mfa_enabled":enabled,"active":active,"history":rows,"current_tracked":principal.session_id.is_some()}),
    ))
}

fn reauthentication_required() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "REAUTH_REQUIRED",
        "Authenticate again to continue",
    )
}

fn tracked_session(principal: &Principal) -> Result<uuid::Uuid, ApiError> {
    principal.session_id.ok_or_else(|| {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "SESSION_UPGRADE_REQUIRED",
            "Sign in again to register this session",
        )
    })
}

async fn lock_session_user(
    conn: &mut sqlx::PgConnection,
    principal: &Principal,
) -> Result<String, ApiError> {
    sqlx::query_scalar(
        "SELECT password_hash FROM users WHERE user_id=$1 AND auth_revision=$2
         AND role=$3 AND is_active FOR UPDATE",
    )
    .bind(principal.user_id)
    .bind(principal.auth_revision)
    .bind(&principal.role)
    .fetch_optional(conn)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::unauthorized)
}

pub(crate) async fn require_recent_auth(
    conn: &mut sqlx::PgConnection,
    principal: &Principal,
) -> Result<(), ApiError> {
    let sid = tracked_session(principal)?;
    lock_session_user(conn, principal).await?;
    let recent: Option<bool> = sqlx::query_scalar(
        "SELECT COALESCE(reauthenticated_at > clock_timestamp() - interval '5 minutes', false)
         FROM auth_sessions WHERE id=$1 AND user_id=$2 AND auth_revision=$3
         AND expires_at>clock_timestamp() AND revoked_at IS NULL FOR UPDATE",
    )
    .bind(sid)
    .bind(principal.user_id)
    .bind(principal.auth_revision)
    .fetch_optional(conn)
    .await
    .map_err(ApiError::storage_from)?;
    match recent {
        Some(true) => Ok(()),
        Some(false) => Err(reauthentication_required()),
        None => Err(ApiError::unauthorized()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reauthentication {
    password: String,
    mfa_code: Option<String>,
}

async fn reauthenticate(
    State(state): State<AppState>,
    principal: Principal,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<Reauthentication>,
) -> Result<StatusCode, ApiError> {
    let sid = tracked_session(&principal)?;
    let mut tx = check_credentials(&state, &principal, ip, input).await?;
    let updated = sqlx::query(
        "UPDATE auth_sessions SET reauthenticated_at=clock_timestamp()
         WHERE id=$1 AND user_id=$2 AND auth_revision=$3 AND expires_at>clock_timestamp() AND revoked_at IS NULL",
    )
    .bind(sid).bind(principal.user_id).bind(principal.auth_revision)
    .execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    if updated.rows_affected() != 1 {
        return Err(ApiError::unauthorized());
    }
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.reauthenticate",
        &principal.username,
        &json!({}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn check_credentials<'a>(
    state: &'a AppState,
    principal: &Principal,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    input: Reauthentication,
) -> Result<sqlx::Transaction<'a, sqlx::Postgres>, ApiError> {
    let sid = tracked_session(principal)?;
    if input.password.is_empty() || input.password.len() > 1024 {
        return Err(ApiError::validation());
    }
    let mut attempt = admit_attempt(&state.auth, &principal.username, ip)?;
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE user_id=$1")
        .bind(principal.user_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::storage_from)?
        .ok_or_else(ApiError::unauthorized)?;
    if !state
        .auth
        .verify_password(input.password, hash.clone())
        .await?
    {
        attempt.failure = true;
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "REAUTH_INVALID",
            "Incorrect credentials",
        ));
    }
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    if lock_session_user(&mut tx, principal).await? != hash {
        return Err(ApiError::unauthorized());
    }
    if crate::admin_mfa::configured(&mut tx, principal.user_id).await?
        && let Err(error) = crate::admin_mfa::verify(
            &mut tx,
            &state.configuration,
            principal.user_id,
            input.mfa_code.as_deref(),
        )
        .await
    {
        attempt.failure = error.code == "MFA_CODE_INVALID";
        return Err(error);
    }
    lock_tracked(&mut tx, principal, sid).await?;
    Ok(tx)
}

async fn lock_tracked(
    conn: &mut sqlx::PgConnection,
    principal: &Principal,
    sid: uuid::Uuid,
) -> Result<(), ApiError> {
    let valid:Option<bool>=sqlx::query_scalar("SELECT true FROM auth_sessions WHERE id=$1 AND user_id=$2 AND auth_revision=$3 AND revoked_at IS NULL AND expires_at>clock_timestamp() FOR UPDATE")
        .bind(sid).bind(principal.user_id).bind(principal.auth_revision).fetch_optional(conn).await.map_err(ApiError::storage_from)?;
    valid.ok_or_else(ApiError::unauthorized)?;
    Ok(())
}

async fn setup_mfa(
    State(state): State<AppState>,
    p: Principal,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<Reauthentication>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut tx = check_credentials(&state, &p, ip, input).await?;
    if crate::admin_mfa::configured(&mut tx, p.user_id).await? {
        return Err(ApiError::conflict(
            "MFA_ALREADY_PROVISIONED",
            "MFA already enabled",
        ));
    }
    let data = crate::admin_mfa::setup(&state.configuration, tracked_session(&p)?, &p.username)?;
    crate::audit::record(
        &mut tx,
        &p.username,
        "auth.mfa.setup",
        &p.username,
        &json!({}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(data))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    challenge: String,
    mfa_code: String,
}

async fn confirm_mfa(
    State(state): State<AppState>,
    p: Principal,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<Confirmation>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let sid = tracked_session(&p)?;
    let mut attempt = admit_attempt(&state.auth, &p.username, ip)?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    lock_session_user(&mut tx, &p).await?;
    lock_tracked(&mut tx, &p, sid).await?;
    if crate::admin_mfa::configured(&mut tx, p.user_id).await? {
        return Err(ApiError::conflict(
            "MFA_ALREADY_PROVISIONED",
            "MFA already enabled",
        ));
    }
    let codes = crate::admin_mfa::activate(
        &mut tx,
        &state.configuration,
        p.user_id,
        sid,
        &input.challenge,
        &input.mfa_code,
    )
    .await
    .inspect_err(|_| attempt.failure = true)?;
    finish_factor_change(tx, &p, "auth.mfa.enable").await?;
    Ok(Json(json!({"recovery_codes":codes})))
}

async fn disable_mfa(
    State(state): State<AppState>,
    p: Principal,
    ip: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<Reauthentication>,
) -> Result<StatusCode, ApiError> {
    let mut tx = check_credentials(&state, &p, ip, input).await?;
    if sqlx::query("DELETE FROM admin_mfa WHERE user_id=$1 AND enrolled_at IS NOT NULL")
        .bind(p.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?
        .rows_affected()
        != 1
    {
        return Err(ApiError::validation());
    }
    finish_factor_change(tx, &p, "auth.mfa.disable").await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn finish_factor_change(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    p: &Principal,
    event: &str,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE users SET auth_revision=auth_revision+1 WHERE user_id=$1")
        .bind(p.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    sqlx::query(
        "UPDATE auth_sessions SET revoked_at=now() WHERE user_id=$1 AND revoked_at IS NULL",
    )
    .bind(p.user_id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    crate::audit::record(
        &mut tx,
        &p.username,
        event,
        &p.username,
        &json!({"sessions_revoked":true}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)
}

async fn logout(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<StatusCode, ApiError> {
    if let Some(sid) = principal.session_id {
        sqlx::query("UPDATE auth_sessions SET revoked_at=now() WHERE id=$1 AND user_id=$2 AND revoked_at IS NULL")
            .bind(sid).bind(principal.user_id).execute(&state.pool).await.map_err(ApiError::storage_from)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn revoke_all_sessions(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<StatusCode, ApiError> {
    let result = revoke_all_attempt(&state, &principal).await;
    crate::audit::failure(
        &state.pool,
        &principal.username,
        "auth.revoke_all_sessions",
        &principal.username,
        &result,
    )
    .await;
    result
}
async fn revoke_all_attempt(
    state: &AppState,
    principal: &Principal,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    require_recent_auth(&mut tx, principal).await?;
    sqlx::query("UPDATE users SET auth_revision=auth_revision+1 WHERE user_id=$1")
        .bind(principal.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let revoked = sqlx::query("UPDATE auth_sessions SET revoked_at=now() WHERE user_id=$1 AND revoked_at IS NULL AND expires_at>now()")
        .bind(principal.user_id).execute(&mut *tx).await.map_err(ApiError::storage_from)?.rows_affected();
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.revoke_all_sessions",
        &principal.username,
        &json!({"outcome":"succeeded","user_id":principal.user_id,"changed":{"sessions_revoked":revoked}}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(StatusCode::NO_CONTENT)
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
    let result = create_user_attempt(&state, &principal, input).await;
    crate::audit::failure(
        &state.pool,
        &principal.username,
        "auth.user_create",
        "users",
        &result,
    )
    .await;
    result
}

async fn create_user_attempt(
    state: &AppState,
    principal: &Principal,
    input: UserCreate,
) -> Result<Json<UserPublic>, ApiError> {
    principal.require_admin()?;
    if !valid_username(&input.username) || !valid_role(&input.role) {
        return Err(ApiError::validation());
    }
    let hash = state.auth.hash_password(input.password).await?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    lock_users(&mut tx).await?;
    require_recent_auth(&mut tx, principal).await?;
    let row=sqlx::query_as::<_,UserRow>("INSERT INTO users(username,password_hash,role,is_active,created_at,auth_revision) VALUES($1,$2,$3,true,now(),1) ON CONFLICT DO NOTHING RETURNING username,user_id,password_hash,role,is_active,created_at,auth_revision")
        .bind(&input.username).bind(hash).bind(&input.role).fetch_optional(&mut *tx).await.map_err(|_| ApiError::storage())?.ok_or_else(|| ApiError::conflict("USERNAME_EXISTS","Username already exists"))?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.user_create",
        &input.username,
        &json!({"outcome":"succeeded","user_id":row.user_id,"changed":{"created":true,"role":row.role,"is_active":row.is_active}}),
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
    let result = update_user_attempt(&state, &principal, username, input).await;
    crate::audit::failure(
        &state.pool,
        &principal.username,
        "auth.user_update",
        "users",
        &result,
    )
    .await;
    result
}

async fn update_user_attempt(
    state: &AppState,
    principal: &Principal,
    username: String,
    input: UserUpdate,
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
    require_recent_auth(&mut tx, principal).await?;
    let old=sqlx::query_as::<_,UserRow>("SELECT username,user_id,password_hash,role,is_active,created_at,auth_revision FROM users WHERE username=$1 FOR UPDATE")
        .bind(&username).fetch_optional(&mut *tx).await.map_err(|_| ApiError::storage())?.ok_or_else(ApiError::not_found)?;
    let role = input.role.unwrap_or_else(|| old.role.clone());
    let active = input.is_active.unwrap_or(old.is_active);
    if old.role == "admin" && old.is_active && (role != "admin" || !active) {
        protect_last_admin(&mut tx).await?;
    }
    let password_changed = hash.is_some();
    let changed = password_changed || old.role != role || old.is_active != active;
    let row=sqlx::query_as::<_,UserRow>("UPDATE users SET password_hash=COALESCE($1,password_hash),role=$2,is_active=$3,auth_revision=auth_revision+$4 WHERE username=$5 RETURNING username,user_id,password_hash,role,is_active,created_at,auth_revision")
        .bind(hash).bind(&role).bind(active).bind(i64::from(changed)).bind(&username).fetch_one(&mut *tx).await.map_err(|_| ApiError::storage())?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "auth.user_update",
        &username,
        &json!({"outcome":if changed {"succeeded"} else {"unchanged"},"user_id":row.user_id,
            "changed":{"before":{"role":old.role,"is_active":old.is_active,"revision":old.auth_revision},
            "after":{"role":role,"is_active":active,"revision":row.auth_revision},
            "password_changed":password_changed}}),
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
    let result = delete_user_attempt(&state, &principal, username).await;
    crate::audit::failure(
        &state.pool,
        &principal.username,
        "auth.user_delete",
        "users",
        &result,
    )
    .await;
    result
}

async fn delete_user_attempt(
    state: &AppState,
    principal: &Principal,
    username: String,
) -> Result<Json<serde_json::Value>, ApiError> {
    principal.require_admin()?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    lock_users(&mut tx).await?;
    require_recent_auth(&mut tx, principal).await?;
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
        &json!({"outcome":"succeeded","user_id":old.user_id,"changed":{"deleted":true,"role":old.role,"is_active":old.is_active}}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"deleted":username})))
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
    let result = bootstrap_attempt(pool, auth, username, password).await;
    crate::audit::failure(pool, "bootstrap", "auth.bootstrap", "users", &result).await;
    result
}
async fn bootstrap_attempt(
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
    crate::audit::record(
        &mut tx,
        "bootstrap",
        "auth.bootstrap",
        username,
        &json!({"outcome":"succeeded","changed":{"created":true,"role":"admin","is_active":true}}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(())
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/mfa/setup", post(setup_mfa))
        .route("/auth/mfa/confirm", post(confirm_mfa))
        .route("/auth/mfa/disable", post(disable_mfa))
        .route("/auth/me", get(me))
        .route("/auth/sessions", get(sessions))
        .route("/auth/reauthenticate", post(reauthenticate))
        .route("/auth/sessions/revoke-all", post(revoke_all_sessions))
        .route("/auth/logout", post(logout))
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
            sid: None,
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
        let token = encode(
            &header,
            &value,
            &EncodingKey::from_secret(&[42; 32]).unwrap(),
        )
        .unwrap();
        assert!(auth.decode(&token).is_ok());
        let mut retired = options();
        retired.signing_keys.remove("previous");
        assert!(AuthService::new(retired).unwrap().decode(&token).is_err());
        header.alg = Algorithm::HS384;
        let token = encode(
            &header,
            &value,
            &EncodingKey::from_secret(&[42; 32]).unwrap(),
        )
        .unwrap();
        assert!(auth.decode(&token).is_err());
        header.alg = Algorithm::HS256;
        header.kid = Some("unknown".into());
        let token = encode(
            &header,
            &value,
            &EncodingKey::from_secret(&[42; 32]).unwrap(),
        )
        .unwrap();
        assert!(auth.decode(&token).is_err());
        let mut current = Header::new(Algorithm::HS256);
        current.kid = Some("current".into());
        let forged = encode(
            &current,
            &value,
            &EncodingKey::from_secret(&[99; 32]).unwrap(),
        )
        .unwrap();
        assert!(auth.decode(&forged).is_err());
        assert!(auth.decode("malformed").is_err());
        assert!(
            auth.decode(
                &encode(
                    &Header::new(Algorithm::HS256),
                    &value,
                    &EncodingKey::from_secret(&[41; 32]).unwrap()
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
