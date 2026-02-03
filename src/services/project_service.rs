use crate::{
    core::{config::Config, error::AppError, state::AppState},
    dto::project_detail::{DeploySummary, ReleaseSummary},
    models::{project::AdminProjectUpdateResponse, project::Project},
    requests::{
        admin_project_update::AdminProjectUpdateRequest,
        create_project::CreateProjectRequest,
        github_link::GithubLinkRequest,
    },
    services::job_service,
};
use std::collections::HashSet;
use tokio::process::Command;
use uuid::Uuid;

pub async fn create_project(
    state: &AppState,
    owner_user_id: String,
    installation_id: Option<i64>,
    payload: CreateProjectRequest,
) -> Result<Project, AppError> {
    let port = allocate_port(&state.pool, &state.config).await?;
    let slug = payload.subdomain.trim().to_string();
    let hostname = format!("{}.{}", slug, state.config.base_domain);
    let branch = payload.branch.clone().or_else(|| Some("main".to_string()));

    ensure_subdomain_available(&state.pool, &slug, &hostname).await?;

    let project_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO projects (id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?)",
    )
    .bind(&project_id)
    .bind(&owner_user_id)
    .bind(&slug)
    .bind(payload.repo_full_name.as_deref())
    .bind(payload.repo_id)
    .bind(branch.as_deref())
    .bind(&slug)
    .bind(&hostname)
    .bind(port as i64)
    .bind(installation_id)
    .execute(&state.pool)
    .await?;

    fetch_project(&state.pool, &project_id).await
}

async fn ensure_subdomain_available(
    pool: &sqlx::SqlitePool,
    subdomain: &str,
    hostname: &str,
) -> Result<(), AppError> {
    let exists = sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM projects WHERE subdomain = ? OR hostname = ? LIMIT 1",
    )
    .bind(subdomain)
    .bind(hostname)
    .fetch_optional(pool)
    .await?;

    if exists.is_some() {
        return Err(AppError::BadRequest("subdomain already taken".into()));
    }

    Ok(())
}

pub async fn list_all_projects(pool: &sqlx::SqlitePool) -> Result<Vec<Project>, AppError> {
    let projects = sqlx::query_as::<_, Project>(
        "SELECT id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id, created_at, updated_at, approved_at FROM projects ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await?;

    Ok(projects)
}

pub async fn list_projects_for_user(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> Result<Vec<Project>, AppError> {
    let projects = sqlx::query_as::<_, Project>(
        "SELECT id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id, created_at, updated_at, approved_at FROM projects WHERE owner_user_id = ? ORDER BY created_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(projects)
}

pub async fn get_project_for_user(
    pool: &sqlx::SqlitePool,
    project_id: &str,
    user_id: &str,
    is_admin: bool,
) -> Result<Project, AppError> {
    let project = fetch_project(pool, project_id).await?;
    if is_admin || project.owner_user_id == user_id {
        return Ok(project);
    }

    Err(AppError::Forbidden("project ownership required".into()))
}

pub async fn list_deploys_for_project(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<Vec<DeploySummary>, AppError> {
    let deploys = sqlx::query_as::<_, DeploySummary>(
        "SELECT id, status, commit_sha, commit_message, created_at, finished_at, error FROM deploys WHERE project_id = ? ORDER BY created_at DESC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;

    Ok(deploys)
}

pub async fn list_releases_for_project(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<Vec<ReleaseSummary>, AppError> {
    let releases = sqlx::query_as::<_, ReleaseSummary>(
        "SELECT id, release_id, deploy_id, commit_sha, path, created_at, is_current FROM releases WHERE project_id = ? ORDER BY created_at DESC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;

    Ok(releases)
}

pub async fn fetch_project_logs(project: &Project, lines: u32) -> Result<String, AppError> {
    let service = format!("dana-{}", project.slug);
    let output = Command::new("journalctl")
        .arg("-u")
    .arg(&service)
    .arg("-n")
    .arg(lines.to_string())
    .output()
    .await?;

    if !output.status.success() {
        return Err(AppError::BadRequest(format!(
            "journalctl failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub async fn fetch_project_status(project: &Project) -> Result<String, AppError> {
    let service = format!("dana-{}", project.slug);
    let output = Command::new("systemctl")
        .arg("is-active")
        .arg(&service)
        .output()
        .await?;

    let status = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if status.is_empty() {
        return Ok("unknown".into());
    }

    Ok(status)
}

pub async fn update_project_status(
    state: &AppState,
    project_id: &str,
    payload: AdminProjectUpdateRequest,
) -> Result<AdminProjectUpdateResponse, AppError> {
    let current = fetch_project(&state.pool, project_id).await?;
    let status = payload.status.as_str();
    let updated = sqlx::query(
        "UPDATE projects SET status = ?, approved_at = CASE WHEN ? = 'active' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') ELSE approved_at END, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
    )
    .bind(status)
    .bind(status)
    .bind(project_id)
    .execute(&state.pool)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("project not found".into()));
    }

    let project = fetch_project(&state.pool, project_id).await?;

    if status == "active" {
        if current.status == "blocked" {
            job_service::enqueue_restart_project_job(&state.pool, &project.id).await?;
        } else if current.status == "pending" {
            job_service::enqueue_project_job(&state.pool, &project.id).await?;
        }
    } else if status == "blocked" {
        if current.status == "active" {
            job_service::enqueue_stop_project_job(&state.pool, &project.id).await?;
        }
    } else if status == "rejected" {
        job_service::enqueue_delete_project_job(&state.pool, &project.id).await?;
    }

    Ok(AdminProjectUpdateResponse {
        deleted: status == "rejected",
        project: if status == "rejected" {
            None
        } else {
            Some(project)
        },
    })
}

pub async fn archive_rejected_project(
    pool: &sqlx::SqlitePool,
    project: &Project,
) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;
    let rejected_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO rejected_projects (id, project_id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id, created_at, updated_at, approved_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&rejected_id)
    .bind(&project.id)
    .bind(&project.owner_user_id)
    .bind(&project.slug)
    .bind(project.repo_full_name.as_deref())
    .bind(project.repo_id)
    .bind(project.branch.as_deref())
    .bind(&project.subdomain)
    .bind(&project.hostname)
    .bind(project.port)
    .bind("rejected")
    .bind(project.installation_id)
    .bind(&project.created_at)
    .bind(&project.updated_at)
    .bind(project.approved_at.as_deref())
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM projects WHERE id = ?")
        .bind(&project.id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn link_github_installation(
    pool: &sqlx::SqlitePool,
    project_id: &str,
    user_id: &str,
    payload: GithubLinkRequest,
) -> Result<Project, AppError> {
    let project = fetch_project(pool, project_id).await?;
    if project.owner_user_id != user_id {
        return Err(AppError::Forbidden("project ownership required".into()));
    }

    sqlx::query(
        "UPDATE projects SET installation_id = ?, repo_id = ?, repo_full_name = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
    )
    .bind(payload.installation_id)
    .bind(payload.repo_id)
    .bind(payload.repo_full_name)
    .bind(project_id)
    .execute(pool)
    .await?;

    fetch_project(pool, project_id).await
}


async fn fetch_project(pool: &sqlx::SqlitePool, project_id: &str) -> Result<Project, AppError> {
    let project = sqlx::query_as::<_, Project>(
        "SELECT id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id, created_at, updated_at, approved_at FROM projects WHERE id = ?",
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await?;

    project.ok_or_else(|| AppError::NotFound("project not found".into()))
}

async fn allocate_port(pool: &sqlx::SqlitePool, config: &Config) -> Result<u16, AppError> {
    let used_ports: HashSet<u16> = sqlx::query_scalar::<_, i64>(
        "SELECT port FROM projects",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .filter_map(|port| u16::try_from(port).ok())
    .collect();

    for port in config.port_range_start..=config.port_range_end {
        if used_ports.contains(&port) {
            continue;
        }

        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }

    Err(AppError::BadRequest("no available ports".into()))
}
