use crate::{core::{config::Config, error::AppError}, models::user::User};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub github_id: i64,
    pub username: String,
    pub is_admin: bool,
    pub iss: String,
    pub iat: i64,
    pub exp: i64,
}

pub fn issue_token(config: &Config, user: &User) -> Result<String, AppError> {
    let now = now_epoch()?;
    let claims = Claims {
        sub: user.id.clone(),
        github_id: user.github_user_id,
        username: user.username.clone(),
        is_admin: user.is_admin,
        iss: config.jwt_issuer.clone(),
        iat: now,
        exp: now + config.jwt_ttl_seconds,
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(config.jwt_secret.as_bytes()),
    )
    .map_err(|_| AppError::Config("failed to sign jwt".into()))?;

    Ok(token)
}

pub fn verify_token(config: &Config, token: &str) -> Result<Claims, AppError> {
    let validation = Validation::default();
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(config.jwt_secret.as_bytes()),
        &validation,
    )
    .map_err(|_| AppError::Unauthorized("invalid token".into()))?;

    if data.claims.iss != config.jwt_issuer {
        return Err(AppError::Unauthorized("invalid token issuer".into()));
    }

    Ok(data.claims)
}

fn now_epoch() -> Result<i64, AppError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AppError::Config("system time error".into()))?
        .as_secs() as i64;
    Ok(now)
}
