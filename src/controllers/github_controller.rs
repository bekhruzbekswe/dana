use crate::{
    core::{error::AppError, state::AppState},
    services::{github_app_service, github_install_service, user_service},
};
use axum::{extract::{Query, State}, http::HeaderMap, response::Redirect, Json};
use reqwest::StatusCode;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct InstallCallbackQuery {
    pub installation_id: Option<i64>,
    pub state: Option<String>,
}

pub async fn start_install(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Redirect, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let app = state
        .config
        .github
        .app
        .as_ref()
        .ok_or_else(|| AppError::Config("github app config required".into()))?;

    let state_token = github_install_service::create_install_state(&state.pool, &user.id, 300).await?;
    let url = format!(
        "https://github.com/apps/{}/installations/new?state={}",
        app.app_slug, state_token
    );

    Ok(Redirect::to(&url))
}

#[derive(serde::Serialize)]
pub struct InstallUrlResponse {
    pub url: String,
}

pub async fn install_url(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<InstallUrlResponse>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let app = state
        .config
        .github
        .app
        .as_ref()
        .ok_or_else(|| AppError::Config("github app config required".into()))?;

    let state_token = github_install_service::create_install_state(&state.pool, &user.id, 300).await?;
    let url = format!(
        "https://github.com/apps/{}/installations/new?state={}",
        app.app_slug, state_token
    );

    Ok(Json(InstallUrlResponse { url }))
}

pub async fn install_callback(
    State(state): State<AppState>,
    Query(query): Query<InstallCallbackQuery>,
) -> Result<Redirect, AppError> {
    let state_value = query
        .state
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("missing state".into()))?;
    let installation_id = query
        .installation_id
        .ok_or_else(|| AppError::BadRequest("missing installation_id".into()))?;

    let user_id = github_install_service::consume_install_state(&state.pool, state_value).await?;
    user_service::update_installation_id(&state.pool, &user_id, installation_id).await?;
    tracing::info!(user_id = %user_id, installation_id, "github app installed");

    let redirect_url = format!(
        "{}/projects/new?connected=1",
        state.config.frontend_base_url.trim_end_matches('/')
    );
    Ok(Redirect::to(&redirect_url))
}

pub async fn list_repos(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<github_app_service::GithubRepo>>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let installation_id = user
        .installation_id
        .ok_or_else(|| AppError::BadRequest("github app not connected".into()))?;
    let app = state
        .config
        .github
        .app
        .as_ref()
        .ok_or_else(|| AppError::Config("github app config required".into()))?;

    let token = github_app_service::exchange_installation_token(
        &state.http,
        app,
        installation_id,
    )
    .await
    .map_err(|err| map_github_install_error(err, &state, &user.id))?;

    let repos = github_app_service::list_installation_repos(&state.http, &token)
        .await
        .map_err(|err| map_github_install_error(err, &state, &user.id))?;
    Ok(Json(repos))
}

fn map_github_install_error(
    err: AppError,
    state: &AppState,
    user_id: &str,
) -> AppError {
    if let AppError::Reqwest(ref req_err) = err {
        if req_err.status() == Some(StatusCode::NOT_FOUND) {
            let pool = state.pool.clone();
            let user_id_value = user_id.to_string();
            tokio::spawn(async move {
                let _ = user_service::clear_installation_id(&pool, &user_id_value).await;
            });
            tracing::warn!(user_id = %user_id, "github app installation missing, cleared");
            return AppError::BadRequest("github app not connected".into());
        }
    }

    err
}
