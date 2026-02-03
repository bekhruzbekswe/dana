use crate::{
    core::{error::AppError, state::AppState},
    services::{deploy_service, lifecycle_service, project_service, provision_service},
};
use tokio::time::{sleep, Duration};
use uuid::Uuid;

const POLL_INTERVAL_MS: u64 = 1500;
const JOB_TIMEOUT_SECS: i64 = 600;
const MAX_ATTEMPTS: i64 = 3;
const BACKOFF_SECS: [i64; 3] = [30, 120, 300];

pub async fn enqueue_project_job(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<String, AppError> {
    enqueue_project_job_with_kind(pool, project_id, "provision_deploy").await
}

pub async fn enqueue_stop_project_job(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<String, AppError> {
    enqueue_project_job_with_kind(pool, project_id, "stop_project").await
}

pub async fn enqueue_restart_project_job(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<String, AppError> {
    enqueue_project_job_with_kind(pool, project_id, "restart_project").await
}

pub async fn enqueue_delete_project_job(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<String, AppError> {
    enqueue_project_job_with_kind(pool, project_id, "delete_project").await
}

async fn enqueue_project_job_with_kind(
    pool: &sqlx::SqlitePool,
    project_id: &str,
    kind: &str,
) -> Result<String, AppError> {
    let job_id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO jobs (id, project_id, kind, status) VALUES (?, ?, ?, 'queued')")
        .bind(&job_id)
        .bind(project_id)
        .bind(kind)
        .execute(pool)
        .await?;

    Ok(job_id)
}

pub fn start_worker(state: AppState) {
    tokio::spawn(async move {
        tracing::info!("job worker started");
        loop {
            if let Err(err) = process_next_job(&state).await {
                tracing::error!(error = %err, "job worker error");
            }
            sleep(Duration::from_millis(POLL_INTERVAL_MS)).await;
        }
    });
}

async fn process_next_job(state: &AppState) -> Result<(), AppError> {
    requeue_stuck_jobs(&state.pool).await?;
    let job = sqlx::query_as::<_, (String, String, String)>(
        "SELECT id, project_id, kind FROM jobs WHERE status = 'queued' AND (next_run_at IS NULL OR next_run_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now')) ORDER BY created_at ASC LIMIT 1",
    )
    .fetch_optional(&state.pool)
    .await?;

    let Some((job_id, project_id, kind)) = job else {
        return Ok(());
    };

    let updated = sqlx::query(
        "UPDATE jobs SET status = 'running', started_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), attempts = attempts + 1 WHERE id = ? AND status = 'queued' AND (next_run_at IS NULL OR next_run_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
    )
    .bind(&job_id)
    .execute(&state.pool)
    .await?;

    if updated.rows_affected() == 0 {
        return Ok(());
    }

    let attempts = fetch_job_attempts(&state.pool, &job_id).await.unwrap_or(0);
    tracing::info!(job_id = %job_id, project_id = %project_id, kind = %kind, attempts = attempts, "job started");

    let result = match kind.as_str() {
        "provision_deploy" => run_provision_deploy(state, &project_id).await,
        "stop_project" => run_stop_project(state, &project_id).await,
        "restart_project" => run_restart_project(state, &project_id).await,
        "delete_project" => run_delete_project(state, &project_id).await,
        _ => Err(AppError::BadRequest("unknown job kind".into())),
    };

    match result {
        Ok(_) => {
            sqlx::query(
                "UPDATE jobs SET status = 'succeeded', finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
            )
            .bind(&job_id)
            .execute(&state.pool)
            .await?;
            tracing::info!(job_id = %job_id, "job succeeded");
        }
        Err(err) => {
            handle_job_failure(&state.pool, &job_id, attempts, &err).await?;
        }
    }

    Ok(())
}

async fn run_provision_deploy(state: &AppState, project_id: &str) -> Result<(), AppError> {
    let project = match fetch_project(&state.pool, project_id).await? {
        Some(project) => project,
        None => {
            tracing::warn!(project_id = %project_id, "project missing, skipping job");
            return Ok(());
        }
    };

    if state.config.enable_provisioning {
        tracing::info!(project_id = %project.id, "provisioning start");
        provision_service::provision_project(state, &project).await?;
        tracing::info!(project_id = %project.id, "provisioning complete");
    } else {
        tracing::warn!(project_id = %project.id, "provisioning disabled, skipping");
    }

    if state.config.enable_deploy {
        tracing::info!(project_id = %project.id, "deploy start");
        let deploy_id = deploy_service::create_deploy_record(&state.pool, &project.id).await?;
        deploy_service::execute_deploy(state, &project.id, &deploy_id).await?;
        tracing::info!(project_id = %project.id, deploy_id = %deploy_id, "deploy complete");
    } else {
        tracing::warn!(project_id = %project.id, "deploy disabled, skipping");
    }

    Ok(())
}

async fn run_stop_project(state: &AppState, project_id: &str) -> Result<(), AppError> {
    let project = match fetch_project(&state.pool, project_id).await? {
        Some(project) => project,
        None => {
            tracing::warn!(project_id = %project_id, "project missing, skipping job");
            return Ok(());
        }
    };
    lifecycle_service::stop_project(state, &project).await
}

async fn run_restart_project(state: &AppState, project_id: &str) -> Result<(), AppError> {
    let project = match fetch_project(&state.pool, project_id).await? {
        Some(project) => project,
        None => {
            tracing::warn!(project_id = %project_id, "project missing, skipping job");
            return Ok(());
        }
    };
    lifecycle_service::restart_project(state, &project).await
}

async fn run_delete_project(state: &AppState, project_id: &str) -> Result<(), AppError> {
    let project = match fetch_project(&state.pool, project_id).await? {
        Some(project) => project,
        None => {
            tracing::warn!(project_id = %project_id, "project missing, skipping job");
            return Ok(());
        }
    };

    if state.config.enable_provisioning {
        lifecycle_service::delete_project(state, &project).await?;
    } else {
        tracing::warn!(project_id = %project.id, "provisioning disabled, skipping cleanup");
    }

    project_service::archive_rejected_project(&state.pool, &project).await?;
    Ok(())
}

async fn fetch_project(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<Option<crate::models::project::Project>, AppError> {
    let project = sqlx::query_as::<_, crate::models::project::Project>(
        "SELECT id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id, created_at, updated_at, approved_at FROM projects WHERE id = ?",
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await?;

    Ok(project)
}

async fn fetch_job_attempts(pool: &sqlx::SqlitePool, job_id: &str) -> Result<i64, AppError> {
    let attempts = sqlx::query_scalar::<_, i64>("SELECT attempts FROM jobs WHERE id = ?")
        .bind(job_id)
        .fetch_optional(pool)
        .await?;
    Ok(attempts.unwrap_or(0))
}

async fn handle_job_failure(
    pool: &sqlx::SqlitePool,
    job_id: &str,
    attempts: i64,
    err: &AppError,
) -> Result<(), AppError> {
    if attempts < MAX_ATTEMPTS {
        let backoff = backoff_for_attempt(attempts);
        sqlx::query(
            "UPDATE jobs SET status = 'queued', error = ?, started_at = NULL, next_run_at = strftime('%Y-%m-%dT%H:%M:%fZ','now', ?) WHERE id = ?",
        )
        .bind(err.to_string())
        .bind(format!("+{} seconds", backoff))
        .bind(job_id)
        .execute(pool)
        .await?;
        tracing::warn!(job_id = %job_id, attempts = attempts, backoff = backoff, error = %err, "job failed, requeued");
        return Ok(());
    }

    sqlx::query(
        "UPDATE jobs SET status = 'failed', error = ?, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
    )
    .bind(err.to_string())
    .bind(job_id)
    .execute(pool)
    .await?;
    tracing::error!(job_id = %job_id, attempts = attempts, error = %err, "job failed");
    Ok(())
}

fn backoff_for_attempt(attempts: i64) -> i64 {
    let index = attempts.saturating_sub(1) as usize;
    let capped = index.min(BACKOFF_SECS.len().saturating_sub(1));
    BACKOFF_SECS[capped]
}

async fn requeue_stuck_jobs(pool: &sqlx::SqlitePool) -> Result<(), AppError> {
    let timeout_secs = JOB_TIMEOUT_SECS;

    let timed_out = sqlx::query_as::<_, (String, i64)>(
        "SELECT id, attempts FROM jobs WHERE status = 'running' AND started_at IS NOT NULL AND (strftime('%s','now') - strftime('%s', started_at)) > ? AND attempts < ?",
    )
    .bind(timeout_secs)
    .bind(MAX_ATTEMPTS)
    .fetch_all(pool)
    .await?;

    for (job_id, attempts) in timed_out {
        let backoff = backoff_for_attempt(attempts);
        sqlx::query(
            "UPDATE jobs SET status = 'queued', error = 'job timed out', started_at = NULL, next_run_at = strftime('%Y-%m-%dT%H:%M:%fZ','now', ?) WHERE id = ?",
        )
        .bind(format!("+{} seconds", backoff))
        .bind(&job_id)
        .execute(pool)
        .await?;
        tracing::warn!(job_id = %job_id, attempts = attempts, backoff = backoff, "requeued timed out job");
    }

    let failed = sqlx::query(
        "UPDATE jobs SET status = 'failed', error = 'job timed out', finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE status = 'running' AND started_at IS NOT NULL AND (strftime('%s','now') - strftime('%s', started_at)) > ? AND attempts >= ?",
    )
    .bind(timeout_secs)
    .bind(MAX_ATTEMPTS)
    .execute(pool)
    .await?;

    if failed.rows_affected() > 0 {
        tracing::error!(count = failed.rows_affected(), "timed out jobs failed");
    }

    Ok(())
}
