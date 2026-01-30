use crate::{
    core::{error::AppError, state::AppState},
    requests::{
        admin_project_update::AdminProjectUpdateRequest,
        create_project::CreateProjectRequest,
    },
    services::{project_service, user_service},
};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};

pub async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateProjectRequest>,
) -> Result<Json<crate::models::project::Project>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    payload.validate()?;

    if user.installation_id.is_none() {
        return Err(AppError::BadRequest("github app not connected".into()));
    }

    let project = project_service::create_project(
        &state,
        user.id,
        user.installation_id,
        payload,
    )
    .await?;
    Ok(Json(project))
}

pub async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<crate::models::project::Project>>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let projects = project_service::list_projects_for_user(&state.pool, &user.id).await?;
    Ok(Json(projects))
}

pub async fn list_pending_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<crate::models::project::Project>>, AppError> {
    user_service::require_admin(&state.pool, &state.config, &headers).await?;
    let projects = project_service::list_all_projects(&state.pool).await?;
    Ok(Json(projects))
}

pub async fn update_project_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
    Json(payload): Json<AdminProjectUpdateRequest>,
) -> Result<Json<crate::models::project::AdminProjectUpdateResponse>, AppError> {
    user_service::require_admin(&state.pool, &state.config, &headers).await?;
    payload.validate()?;

    let response = project_service::update_project_status(&state, &project_id, payload).await?;
    Ok(Json(response))
}
