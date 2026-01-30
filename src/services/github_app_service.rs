use crate::core::{config::GithubAppConfig, error::AppError};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
struct AppClaims {
    iat: i64,
    exp: i64,
    iss: String,
}

pub fn create_app_jwt(config: &GithubAppConfig) -> Result<String, AppError> {
    let key_pem = std::fs::read(&config.private_key_path)?;
    let key = EncodingKey::from_rsa_pem(&key_pem)
        .map_err(|_| AppError::Config("invalid github app private key".into()))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AppError::Config("system time error".into()))?
        .as_secs() as i64;

    let claims = AppClaims {
        iat: now - 30,
        exp: now + 9 * 60,
        iss: config.app_id.clone(),
    };

    let header = Header::new(Algorithm::RS256);
    let token = jsonwebtoken::encode(&header, &claims, &key)
        .map_err(|_| AppError::Config("failed to sign github app jwt".into()))?;
    Ok(token)
}

#[derive(serde::Deserialize)]
struct InstallationTokenResponse {
    token: String,
}

pub async fn exchange_installation_token(
    http: &reqwest::Client,
    config: &GithubAppConfig,
    installation_id: i64,
) -> Result<String, AppError> {
    let jwt = create_app_jwt(config)?;
    let url = format!(
        "https://api.github.com/app/installations/{}/access_tokens",
        installation_id
    );

    let response = http
        .post(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "danad")
        .bearer_auth(jwt)
        .send()
        .await?
        .error_for_status()?;

    let body: InstallationTokenResponse = response.json().await?;
    Ok(body.token)
}

#[derive(serde::Deserialize)]
struct InstallationReposResponse {
    repositories: Vec<GithubRepo>,
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct GithubRepo {
    pub id: i64,
    pub full_name: String,
    pub default_branch: String,
    pub private: bool,
}

pub async fn list_installation_repos(
    http: &reqwest::Client,
    access_token: &str,
) -> Result<Vec<GithubRepo>, AppError> {
    let response = http
        .get("https://api.github.com/installation/repositories")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "danad")
        .bearer_auth(access_token)
        .send()
        .await?
        .error_for_status()?;

    let body: InstallationReposResponse = response.json().await?;
    Ok(body.repositories)
}
