use crate::core::error::AppError;
use rand::{distributions::Alphanumeric, Rng};
use std::time::{SystemTime, UNIX_EPOCH};

pub async fn create_auth_code(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    ttl_seconds: i64,
) -> Result<String, AppError> {
    let code: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect();

    let expires_at = now_epoch()? + ttl_seconds;

    sqlx::query("INSERT INTO auth_codes (code, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(&code)
        .bind(user_id)
        .bind(expires_at)
        .execute(pool)
        .await?;

    Ok(code)
}

pub async fn exchange_auth_code(
    pool: &sqlx::SqlitePool,
    code: &str,
) -> Result<String, AppError> {
    let record = sqlx::query_as::<_, (String, i64)>(
        "SELECT user_id, expires_at FROM auth_codes WHERE code = ?",
    )
    .bind(code)
    .fetch_optional(pool)
    .await?;

    let (user_id, expires_at) = record.ok_or_else(|| AppError::BadRequest("invalid auth code".into()))?;
    if now_epoch()? > expires_at {
        sqlx::query("DELETE FROM auth_codes WHERE code = ?")
            .bind(code)
            .execute(pool)
            .await?;
        return Err(AppError::BadRequest("auth code expired".into()));
    }

    sqlx::query("DELETE FROM auth_codes WHERE code = ?")
        .bind(code)
        .execute(pool)
        .await?;

    Ok(user_id)
}

fn now_epoch() -> Result<i64, AppError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AppError::Config("system time error".into()))?
        .as_secs() as i64;
    Ok(now)
}
