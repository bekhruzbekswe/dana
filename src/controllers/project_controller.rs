use crate::{
    core::{error::AppError, state::AppState},
    dto::project_detail::{ProjectLogsResponse, ProjectStatusResponse},
    dto::project_public::ProjectPublic,
    requests::{
        admin_project_update::AdminProjectUpdateRequest,
        create_project::CreateProjectRequest,
    },
    services::{project_service, user_service},
};
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct LogsQuery {
    pub lines: Option<u32>,
}

pub async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateProjectRequest>,
) -> Result<Json<ProjectPublic>, AppError> {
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
    Ok(Json(project_to_public(&project)))
}

pub async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ProjectPublic>>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let projects = project_service::list_projects_for_user(&state.pool, &user.id).await?;
    Ok(Json(projects.iter().map(project_to_public).collect()))
}

pub async fn get_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectPublic>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let project = project_service::get_project_for_user(
        &state.pool,
        &project_id,
        &user.id,
        user.is_admin,
    )
    .await?;
    Ok(Json(project_to_public(&project)))
}

pub async fn list_project_deploys(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<crate::dto::project_detail::DeploySummary>>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    project_service::get_project_for_user(&state.pool, &project_id, &user.id, user.is_admin)
        .await?;
    let deploys = project_service::list_deploys_for_project(&state.pool, &project_id).await?;
    Ok(Json(deploys))
}

pub async fn list_project_releases(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<crate::dto::project_detail::ReleaseSummary>>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    project_service::get_project_for_user(&state.pool, &project_id, &user.id, user.is_admin)
        .await?;
    let releases = project_service::list_releases_for_project(&state.pool, &project_id).await?;
    Ok(Json(releases))
}

pub async fn get_project_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<ProjectLogsResponse>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let project = project_service::get_project_for_user(
        &state.pool,
        &project_id,
        &user.id,
        user.is_admin,
    )
    .await?;
    let lines = query.lines.unwrap_or(200).min(2000);
    let logs = project_service::fetch_project_logs(&project, lines).await?;
    Ok(Json(ProjectLogsResponse { logs }))
}

pub async fn get_project_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectStatusResponse>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    let project = project_service::get_project_for_user(
        &state.pool,
        &project_id,
        &user.id,
        user.is_admin,
    )
    .await?;
    let status = project_service::fetch_project_status(&project).await?;
    Ok(Json(ProjectStatusResponse { status }))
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

fn project_to_public(project: &crate::models::project::Project) -> ProjectPublic {
    ProjectPublic {
        id: project.id.clone(),
        slug: project.slug.clone(),
        repo_full_name: project.repo_full_name.clone(),
        branch: project.branch.clone(),
        subdomain: project.subdomain.clone(),
        hostname: project.hostname.clone(),
        status: project.status.clone(),
        created_at: project.created_at.clone(),
        updated_at: project.updated_at.clone(),
        approved_at: project.approved_at.clone(),
    }
}
