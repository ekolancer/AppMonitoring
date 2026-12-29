use crate::{configuration::ConfigurationService, error::ApiError};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use data_encoding::{BASE32_NOPAD, HEXUPPER};
use hmac::{Hmac, Mac};
use rand::{RngCore, rngs::OsRng};
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use subtle::ConstantTimeEq;
use uuid::Uuid;

const STEP_SECONDS: i64 = 30;
const RECOVERY_COUNT: usize = 8;

fn error(code: &'static str, message: &'static str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, code, message)
}

fn setup_required() -> ApiError {
    error(
        "MFA_ENROLLMENT_REQUIRED",
        "Account MFA enrollment is required",
    )
}

fn invalid_code() -> ApiError {
    error(
        "MFA_CODE_INVALID",
        "Invalid, expired or already used MFA code",
    )
}

fn totp(seed: &[u8], step: i64) -> [u8; 6] {
    let mut mac = Hmac::<Sha1>::new_from_slice(seed).expect("HMAC accepts this key length");
    mac.update(&(step as u64).to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 15) as usize;
    let mut number = (u32::from_be_bytes(hash[offset..offset + 4].try_into().unwrap())
        & 0x7fff_ffff)
        % 1_000_000;
    let mut code = [b'0'; 6];
    for digit in code.iter_mut().rev() {
        *digit += (number % 10) as u8;
        number /= 10;
    }
    code
}

fn matching_step(seed: &[u8], code: &str, now: i64, last: Option<i64>) -> Option<i64> {
    let current = now.div_euclid(STEP_SECONDS);
    (current.saturating_sub(1)..=current.saturating_add(1))
        .rev()
        .filter(|step| *step >= 0 && last.is_none_or(|value| *step > value))
        .find(|step| bool::from(totp(seed, *step).ct_eq(code.as_bytes())))
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut value = [0u8; N];
    OsRng.fill_bytes(&mut value);
    value
}

fn recovery_digest(value: &str) -> Option<[u8; 32]> {
    let mut code = [0u8; 32];
    let mut count = 0;
    for digit in value.bytes().filter(|digit| *digit != b'-') {
        if count == code.len() || !digit.is_ascii_hexdigit() {
            return None;
        }
        code[count] = digit.to_ascii_uppercase();
        count += 1;
    }
    (count == code.len()).then(|| Sha256::digest(code).into())
}

#[derive(sqlx::FromRow)]
struct Factor {
    seed_envelope: String,
    setup_expires_at: DateTime<Utc>,
    enrolled_at: Option<DateTime<Utc>>,
    last_step: Option<i64>,
}

pub(crate) struct Verification {
    pub method: &'static str,
    pub recovery_codes: Vec<String>,
}

pub(crate) async fn configured(conn: &mut PgConnection, id: Uuid) -> Result<bool, ApiError> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM admin_mfa WHERE user_id=$1)")
        .bind(id)
        .fetch_one(conn)
        .await
        .map_err(ApiError::storage_from)
}

// A setup challenge is bound to the authenticated session. Starting or
// abandoning it never changes the login policy or replaces an existing seed.
pub(crate) fn setup(
    config: &ConfigurationService,
    sid: Uuid,
    username: &str,
) -> Result<Value, ApiError> {
    let expires = Utc::now() + chrono::Duration::minutes(5);
    let secret = BASE32_NOPAD.encode(&random_bytes::<20>());
    let mut details = setup_details(username, &secret, expires)?;
    details["challenge"] =
        json!(config.seal_setup(sid, &format!("{}:{secret}", expires.timestamp()))?);
    Ok(details)
}

pub(crate) async fn activate(
    conn: &mut PgConnection,
    config: &ConfigurationService,
    id: Uuid,
    sid: Uuid,
    challenge: &str,
    code: &str,
) -> Result<Vec<String>, ApiError> {
    let expired = || error("MFA_SETUP_EXPIRED", "Restart authenticator setup");
    if challenge.len() > 2048 {
        return Err(expired());
    }
    let opened = config.open_setup(sid, challenge).map_err(|_| expired())?;
    let (expiry, secret) = opened.split_once(':').ok_or_else(expired)?;
    let expires = DateTime::<Utc>::from_timestamp(expiry.parse().map_err(|_| expired())?, 0)
        .ok_or_else(expired)?;
    if expires <= Utc::now() {
        return Err(expired());
    }
    let envelope = config.seal_mfa_seed(id, secret)?;
    sqlx::query("INSERT INTO admin_mfa(user_id,seed_envelope,setup_expires_at) VALUES($1,$2,$3)")
        .bind(id)
        .bind(envelope)
        .bind(expires)
        .execute(&mut *conn)
        .await
        .map_err(ApiError::storage_from)?;
    Ok(verify(conn, config, id, Some(code)).await?.recovery_codes)
}

/// Called inside the login transaction after locking and validating the user row.
pub(crate) async fn verify(
    conn: &mut PgConnection,
    config: &ConfigurationService,
    user_id: Uuid,
    code: Option<&str>,
) -> Result<Verification, ApiError> {
    let factor = sqlx::query_as::<_, Factor>(
        "SELECT seed_envelope,setup_expires_at,enrolled_at,last_step FROM admin_mfa
         WHERE user_id=$1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(setup_required)?;
    let now = Utc::now();
    let pending = factor.enrolled_at.is_none();
    if pending && factor.setup_expires_at <= now {
        return Err(setup_required());
    }
    let code = code
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            error(
                "MFA_CODE_REQUIRED",
                "Enter an authenticator code or a recovery code",
            )
        })?;
    if code.len() == 6 && code.bytes().all(|digit| digit.is_ascii_digit()) {
        let secret = config.open_mfa_seed(user_id, &factor.seed_envelope)?;
        let seed = BASE32_NOPAD
            .decode(secret.as_bytes())
            .map_err(|_| ApiError::storage())?;
        let step = matching_step(&seed, code, now.timestamp(), factor.last_step)
            .ok_or_else(invalid_code)?;
        sqlx::query("UPDATE admin_mfa SET enrolled_at=COALESCE(enrolled_at,$2),last_step=$3 WHERE user_id=$1")
            .bind(user_id).bind(now).bind(step).execute(&mut *conn).await.map_err(ApiError::storage_from)?;
        let mut recovery_codes = Vec::new();
        if pending {
            for _ in 0..RECOVERY_COUNT {
                let code = HEXUPPER.encode(&random_bytes::<16>());
                let digest = recovery_digest(&code).expect("generated recovery code");
                sqlx::query("INSERT INTO admin_mfa_recovery_codes(user_id,digest) VALUES($1,$2)")
                    .bind(user_id)
                    .bind(digest.as_slice())
                    .execute(&mut *conn)
                    .await
                    .map_err(ApiError::storage_from)?;
                recovery_codes.push(code);
            }
        }
        Ok(Verification {
            method: if pending { "enrollment" } else { "totp" },
            recovery_codes,
        })
    } else if !pending {
        let digest = recovery_digest(code).ok_or_else(invalid_code)?;
        let consumed =
            sqlx::query("DELETE FROM admin_mfa_recovery_codes WHERE user_id=$1 AND digest=$2")
                .bind(user_id)
                .bind(digest.as_slice())
                .execute(conn)
                .await
                .map_err(ApiError::storage_from)?;
        if consumed.rows_affected() != 1 {
            return Err(invalid_code());
        }
        Ok(Verification {
            method: "recovery_code",
            recovery_codes: Vec::new(),
        })
    } else {
        Err(invalid_code())
    }
}

/// The deployment operator provisions the authenticator out of band.
pub async fn provision(
    pool: &PgPool,
    config: &ConfigurationService,
    username: &str,
    reset: bool,
) -> Result<Value, ApiError> {
    let result = provision_attempt(pool, config, username, reset).await;
    crate::audit::failure(
        pool,
        "maintenance-cli",
        "auth.mfa.provision",
        "users",
        &result,
    )
    .await;
    result
}
async fn provision_attempt(
    pool: &PgPool,
    config: &ConfigurationService,
    username: &str,
    reset: bool,
) -> Result<Value, ApiError> {
    let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
    let id: Uuid =
        sqlx::query_scalar("SELECT user_id FROM users WHERE username=$1 AND is_active FOR UPDATE")
            .bind(username)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?
            .ok_or_else(ApiError::not_found)?;
    let now = Utc::now();
    let existing: Option<(Option<DateTime<Utc>>, DateTime<Utc>)> =
        sqlx::query_as("SELECT enrolled_at,setup_expires_at FROM admin_mfa WHERE user_id=$1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    if !reset && existing.is_some_and(|(enrolled, expires)| enrolled.is_some() || expires > now) {
        return Err(ApiError::conflict(
            "MFA_ALREADY_PROVISIONED",
            "Account MFA already provisioned",
        ));
    }
    let expires = now + chrono::Duration::minutes(30);
    let secret = BASE32_NOPAD.encode(&random_bytes::<20>());
    let envelope = config.seal_mfa_seed(id, &secret)?;
    sqlx::query("DELETE FROM admin_mfa WHERE user_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    sqlx::query("INSERT INTO admin_mfa(user_id,seed_envelope,setup_expires_at) VALUES($1,$2,$3)")
        .bind(id)
        .bind(envelope)
        .bind(expires)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    sqlx::query("UPDATE users SET auth_revision=auth_revision+1 WHERE user_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    crate::audit::record(
        &mut tx,
        "maintenance-cli",
        "auth.mfa.provision",
        username,
        &json!({"outcome":"succeeded","user_id":id,"changed":{"reset":reset,"sessions_revoked":true}}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;

    setup_details(username, &secret, expires)
}

fn setup_details(username: &str, secret: &str, expires: DateTime<Utc>) -> Result<Value, ApiError> {
    let mut uri = url::Url::parse("otpauth://totp/").expect("TOTP URI base");
    uri.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .push(&format!("AppMon:{username}"));
    uri.query_pairs_mut()
        .append_pair("secret", secret)
        .append_pair("issuer", "AppMon")
        .append_pair("algorithm", "SHA1")
        .append_pair("digits", "6")
        .append_pair("period", "30");
    Ok(
        json!({"username":username, "setup_key":secret, "otpauth_uri":uri.as_str(), "expires_at":expires}),
    )
}

#[cfg(test)]
pub(crate) fn fixture_code(seed: &str) -> String {
    let seed = BASE32_NOPAD.decode(seed.as_bytes()).unwrap();
    String::from_utf8(totp(&seed, Utc::now().timestamp().div_euclid(STEP_SECONDS)).to_vec())
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totp_matches_rfc_vector_and_rejects_previous_steps() {
        let seed = b"12345678901234567890";
        assert_eq!(&totp(seed, 1), b"287082");
        assert_eq!(matching_step(seed, "287082", 59, None), Some(1));
        assert_eq!(matching_step(seed, "287082", 59, Some(1)), None);
        assert_eq!(matching_step(seed, "287082", 120, None), None);
    }

    #[test]
    fn recovery_code_normalizes_separators_without_reducing_entropy() {
        let raw = "AABBCCDDEEFF00112233445566778899";
        let grouped = "aabb-ccdd-eeff-0011-2233-4455-6677-8899";
        assert!(recovery_digest(raw).is_some());
        assert_eq!(recovery_digest(raw), recovery_digest(grouped));
        assert!(recovery_digest("123456").is_none());
    }
}
