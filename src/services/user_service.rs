use crate::{core::{config::Config, error::AppError}, models::user::User, services::jwt_service};
use axum::http::HeaderMap;

pub async fn require_user(
    pool: &sqlx::SqlitePool,
    config: &Config,
    headers: &HeaderMap,
) -> Result<User, AppError> {
    let token = extract_bearer_token(headers)?;
    let claims = jwt_service::verify_token(config, &token)?;
    let user_id = claims.sub;
    let user = find_user_by_id(pool, &user_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("unknown user".into()))?;
    Ok(user)
}

pub async fn require_admin(
    pool: &sqlx::SqlitePool,
    config: &Config,
    headers: &HeaderMap,
) -> Result<User, AppError> {
    let user = require_user(pool, config, headers).await?;
    if !user.is_admin {
        return Err(AppError::Forbidden("admin access required".into()));
    }
    Ok(user)
}

pub async fn update_installation_id(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    installation_id: i64,
) -> Result<(), AppError> {
    sqlx::query("UPDATE users SET installation_id = ? WHERE id = ?")
        .bind(installation_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn clear_installation_id(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> Result<(), AppError> {
    sqlx::query("UPDATE users SET installation_id = NULL WHERE id = ?")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

async fn find_user_by_id(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> Result<Option<User>, AppError> {
    let user = sqlx::query_as::<_, User>(
        "SELECT id, github_user_id, email, username, is_admin, installation_id, avatar_url, created_at FROM users WHERE id = ?",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(user)
}

fn extract_bearer_token(headers: &HeaderMap) -> Result<String, AppError> {
    let value = headers
        .get("authorization")
        .ok_or_else(|| AppError::Unauthorized("missing authorization header".into()))?;

    let raw = value
        .to_str()
        .map_err(|_| AppError::Unauthorized("invalid authorization header".into()))?;

    let token = raw
        .strip_prefix("Bearer ")
        .ok_or_else(|| AppError::Unauthorized("invalid bearer token".into()))?
        .trim()
        .to_string();

    if token.is_empty() {
        return Err(AppError::Unauthorized("empty bearer token".into()));
    }

    Ok(token)
}
