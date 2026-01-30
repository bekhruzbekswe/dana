use crate::{
    core::{error::AppError, state::AppState},
    requests::oauth::OAuthCallbackQuery,
    requests::oauth_exchange::OAuthExchangeRequest,
    services::{auth_code_service, auth_service, jwt_service},
};
use axum::{extract::{Query, State}, response::Redirect, Json};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};

pub async fn start_github_oauth(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, Redirect), AppError> {
    let (oauth_state, url) = auth_service::build_oauth_redirect(&state.config.github.oauth)?;

    let cookie = Cookie::build(("dana_oauth_state", oauth_state))
        .http_only(true)
        .same_site(SameSite::Lax)
        .path("/")
        .build();

    Ok((jar.add(cookie), Redirect::to(url.as_str())))
}

pub async fn github_oauth_callback(
    State(state): State<AppState>,
    jar: CookieJar,
    Query(query): Query<OAuthCallbackQuery>,
) -> Result<(CookieJar, Redirect), AppError> {
    query.validate()?;
    let expected_state = jar
        .get("dana_oauth_state")
        .map(|cookie| cookie.value().to_string())
        .ok_or_else(|| AppError::BadRequest("missing oauth state cookie".into()))?;

    if expected_state != query.state {
        return Err(AppError::BadRequest("oauth state mismatch".into()));
    }

    let token = auth_service::exchange_code(
        &state.http,
        &state.config.github.oauth,
        &query.code,
        &query.state,
    )
    .await?;

    let github_user = auth_service::fetch_github_user(&state.http, &token).await?;
    let user = auth_service::upsert_user(&state.pool, github_user).await?;
    tracing::info!(user_id = %user.id, "oauth login completed");

    let auth_code = auth_code_service::create_auth_code(&state.pool, &user.id, 90).await?;
    let redirect_url = format!(
        "{}/oauth/success?code={}",
        state.config.frontend_base_url.trim_end_matches('/'),
        auth_code
    );

    let cleared = jar.remove(Cookie::new("dana_oauth_state", ""));
    Ok((cleared, Redirect::to(&redirect_url)))
}

#[derive(serde::Serialize)]
pub struct OAuthExchangeResponse {
    pub access_token: String,
    pub user: crate::models::user::User,
}

pub async fn exchange_oauth_code(
    State(state): State<AppState>,
    Json(payload): Json<OAuthExchangeRequest>,
) -> Result<Json<OAuthExchangeResponse>, AppError> {
    payload.validate()?;
    let user_id = auth_code_service::exchange_auth_code(&state.pool, &payload.code).await?;
    let user = sqlx::query_as::<_, crate::models::user::User>(
        "SELECT id, github_user_id, email, username, is_admin, installation_id, avatar_url, created_at FROM users WHERE id = ?",
    )
    .bind(&user_id)
    .fetch_one(&state.pool)
    .await?;

    let token = jwt_service::issue_token(&state.config, &user)?;
    tracing::info!(user_id = %user.id, "jwt issued");
    Ok(Json(OAuthExchangeResponse { access_token: token, user }))
}
