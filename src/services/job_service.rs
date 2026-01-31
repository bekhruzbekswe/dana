use crate::{
    core::{error::AppError, state::AppState},
    services::{deploy_service, provision_service},
};
use tokio::time::{sleep, Duration};
use uuid::Uuid;

const POLL_INTERVAL_MS: u64 = 1500;

pub async fn enqueue_project_job(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<String, AppError> {
    let job_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO jobs (id, project_id, kind, status) VALUES (?, ?, 'provision_deploy', 'queued')",
    )
    .bind(&job_id)
    .bind(project_id)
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
    let job = sqlx::query_as::<_, (String, String, String)>(
        "SELECT id, project_id, kind FROM jobs WHERE status = 'queued' ORDER BY created_at ASC LIMIT 1",
    )
    .fetch_optional(&state.pool)
    .await?;

    let Some((job_id, project_id, kind)) = job else {
        return Ok(());
    };

    let updated = sqlx::query(
        "UPDATE jobs SET status = 'running', started_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), attempts = attempts + 1 WHERE id = ? AND status = 'queued'",
    )
    .bind(&job_id)
    .execute(&state.pool)
    .await?;

    if updated.rows_affected() == 0 {
        return Ok(());
    }

    tracing::info!(job_id = %job_id, project_id = %project_id, kind = %kind, "job started");

    let result = match kind.as_str() {
        "provision_deploy" => run_provision_deploy(state, &project_id).await,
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
            sqlx::query(
                "UPDATE jobs SET status = 'failed', error = ?, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
            )
            .bind(err.to_string())
            .bind(&job_id)
            .execute(&state.pool)
            .await?;
            tracing::error!(job_id = %job_id, error = %err, "job failed");
        }
    }

    Ok(())
}

async fn run_provision_deploy(state: &AppState, project_id: &str) -> Result<(), AppError> {
    let project = sqlx::query_as::<_, crate::models::project::Project>(
        "SELECT id, owner_user_id, slug, repo_full_name, repo_id, branch, subdomain, hostname, port, status, installation_id, created_at, updated_at, approved_at FROM projects WHERE id = ?",
    )
    .bind(project_id)
    .fetch_one(&state.pool)
    .await?;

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
