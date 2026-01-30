use crate::{
    core::{config::GithubOAuthConfig, error::AppError},
    dto::{github_user::GithubUser, new_user::NewUser},
    models::user::User,
};
use rand::{distributions::Alphanumeric, Rng};
use url::Url;
use uuid::Uuid;

pub fn build_oauth_redirect(
    oauth: &GithubOAuthConfig,
) -> Result<(String, Url), AppError> {
    let oauth_state: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect();

    let mut url = Url::parse("https://github.com/login/oauth/authorize")?;
    url.query_pairs_mut()
        .append_pair("client_id", &oauth.client_id)
        .append_pair("redirect_uri", &oauth.callback_url)
        .append_pair("scope", "read:user user:email")
        .append_pair("state", &oauth_state);

    Ok((oauth_state, url))
}

#[derive(serde::Deserialize)]
struct TokenResponse {
    access_token: String,
}

pub async fn exchange_code(
    http: &reqwest::Client,
    oauth: &GithubOAuthConfig,
    code: &str,
    oauth_state: &str,
) -> Result<String, AppError> {
    let token = http
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .header("User-Agent", "danad")
        .form(&[
            ("client_id", oauth.client_id.as_str()),
            ("client_secret", oauth.client_secret.as_str()),
            ("code", code),
            ("redirect_uri", oauth.callback_url.as_str()),
            ("state", oauth_state),
        ])
        .send()
        .await?
        .error_for_status()?;

    let token: TokenResponse = token.json().await?;
    Ok(token.access_token)
}

pub async fn fetch_github_user(
    http: &reqwest::Client,
    token: &str,
) -> Result<GithubUser, AppError> {
    let user = http
        .get("https://api.github.com/user")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "danad")
        .bearer_auth(token)
        .send()
        .await?
        .error_for_status()?;

    let mut user: GithubUser = user.json().await?;

    if user.email.is_none() {
        if let Some(email) = fetch_primary_email(http, token).await? {
            user.email = Some(email);
        }
    }

    Ok(user)
}

#[derive(serde::Deserialize)]
struct GithubEmail {
    email: String,
    primary: bool,
    verified: bool,
}

async fn fetch_primary_email(
    http: &reqwest::Client,
    token: &str,
) -> Result<Option<String>, AppError> {
    let resp = http
        .get("https://api.github.com/user/emails")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "danad")
        .bearer_auth(token)
        .send()
        .await?
        .error_for_status()?;

    let emails: Vec<GithubEmail> = resp.json().await?;

    Ok(emails
        .into_iter()
        .find(|email| email.primary && email.verified)
        .map(|email| email.email))
}

pub async fn upsert_user(
    pool: &sqlx::SqlitePool,
    github_user: GithubUser,
) -> Result<User, AppError> {
    let existing = sqlx::query_as::<_, User>(
        "SELECT id, github_user_id, email, username, is_admin, installation_id, avatar_url, created_at FROM users WHERE github_user_id = ?",
    )
    .bind(github_user.id)
    .fetch_optional(pool)
    .await?;

    match existing {
        Some(user) => {
            sqlx::query("UPDATE users SET email = ?, username = ?, avatar_url = ? WHERE id = ?")
                .bind(github_user.email.as_deref())
                .bind(github_user.login)
                .bind(github_user.avatar_url.as_deref())
                .bind(&user.id)
                .execute(pool)
                .await?;

            let refreshed = sqlx::query_as::<_, User>(
                "SELECT id, github_user_id, email, username, is_admin, installation_id, avatar_url, created_at FROM users WHERE id = ?",
            )
            .bind(&user.id)
            .fetch_one(pool)
            .await?;

            Ok(refreshed)
        }
        None => {
            let new_user = NewUser {
                id: Uuid::new_v4().to_string(),
                github_user_id: github_user.id,
                email: github_user.email,
                username: github_user.login,
            };

            sqlx::query(
                "INSERT INTO users (id, github_user_id, email, username, is_admin, avatar_url) VALUES (?, ?, ?, ?, 0, ?)",
            )
            .bind(&new_user.id)
            .bind(new_user.github_user_id)
            .bind(new_user.email.as_deref())
            .bind(&new_user.username)
            .bind(github_user.avatar_url.as_deref())
            .execute(pool)
            .await?;

            let inserted = sqlx::query_as::<_, User>(
                "SELECT id, github_user_id, email, username, is_admin, installation_id, avatar_url, created_at FROM users WHERE id = ?",
            )
            .bind(&new_user.id)
            .fetch_one(pool)
            .await?;

            Ok(inserted)
        }
    }
}
