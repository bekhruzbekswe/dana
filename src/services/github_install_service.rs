use crate::core::error::AppError;
use rand::{distributions::Alphanumeric, Rng};
use std::time::{SystemTime, UNIX_EPOCH};

pub async fn create_install_state(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    ttl_seconds: i64,
) -> Result<String, AppError> {
    let state: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect();

    let expires_at = now_epoch()? + ttl_seconds;
    sqlx::query(
        "INSERT INTO github_install_states (state, user_id, expires_at) VALUES (?, ?, ?)",
    )
    .bind(&state)
    .bind(user_id)
    .bind(expires_at)
    .execute(pool)
    .await?;

    Ok(state)
}

pub async fn consume_install_state(
    pool: &sqlx::SqlitePool,
    state: &str,
) -> Result<String, AppError> {
    let record = sqlx::query_as::<_, (String, i64)>(
        "SELECT user_id, expires_at FROM github_install_states WHERE state = ?",
    )
    .bind(state)
    .fetch_optional(pool)
    .await?;

    let (user_id, expires_at) = record
        .ok_or_else(|| AppError::BadRequest("invalid install state".into()))?;
    if now_epoch()? > expires_at {
        sqlx::query("DELETE FROM github_install_states WHERE state = ?")
            .bind(state)
            .execute(pool)
            .await?;
        return Err(AppError::BadRequest("install state expired".into()));
    }

    sqlx::query("DELETE FROM github_install_states WHERE state = ?")
        .bind(state)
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
