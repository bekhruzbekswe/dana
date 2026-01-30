use crate::{
    core::{error::AppError, state::AppState},
    requests::github_link::GithubLinkRequest,
    services::{project_service, user_service},
};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};

pub async fn link_github_installation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
    Json(payload): Json<GithubLinkRequest>,
) -> Result<Json<crate::models::project::Project>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    payload.validate()?;

    let project = project_service::link_github_installation(
        &state.pool,
        &project_id,
        &user.id,
        payload,
    )
    .await?;

    Ok(Json(project))
}
