use crate::{
    core::{error::AppError, state::AppState},
    models::project::Project,
    services::github_app_service,
};
use std::path::{Path, PathBuf};
use tokio::{
    net::TcpStream,
    process::Command,
    time::{sleep, Duration},
};
use uuid::Uuid;

pub async fn create_deploy_record(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<String, AppError> {
    let deploy_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO deploys (id, project_id, status) VALUES (?, ?, 'queued')",
    )
    .bind(&deploy_id)
    .bind(project_id)
    .execute(pool)
    .await?;

    Ok(deploy_id)
}

pub async fn execute_deploy(
    state: &AppState,
    project_id: &str,
    deploy_id: &str,
) -> Result<(), AppError> {
    run_deploy(state, project_id, deploy_id).await
}

async fn run_deploy(state: &AppState, project_id: &str, deploy_id: &str) -> Result<(), AppError> {
    let _guard = acquire_lock(&state, project_id).await?;
    let project = fetch_project(&state.pool, project_id).await?;
    let previous = fetch_current_release(&state.pool, &project.id).await?;

    let result = run_deploy_steps(state, &project, deploy_id).await;
    if let Err(err) = result {
        handle_deploy_failure(state, &project, deploy_id, previous, &err).await?;
        return Err(err);
    }

    Ok(())
}

async fn run_deploy_steps(
    state: &AppState,
    project: &Project,
    deploy_id: &str,
) -> Result<(), AppError> {
    update_deploy_status(&state.pool, deploy_id, "building", None).await?;
    sync_repo(state, project).await?;
    let (commit_sha, commit_message) = get_commit_info(state, project).await?;
    update_deploy_commit_info(&state.pool, deploy_id, &commit_sha, commit_message.as_deref())
        .await?;
    build_project(state, project).await?;

    update_deploy_status(&state.pool, deploy_id, "deploying", None).await?;
    let release_id = create_release(state, project).await?;
    restart_service(&project.slug).await?;
    verify_health(project.port as u16).await?;

    record_release(state, project, deploy_id, &release_id, &commit_sha).await?;
    prune_releases(state, project).await?;

    update_deploy_status(&state.pool, deploy_id, "succeeded", None).await?;
    Ok(())
}

async fn acquire_lock(state: &AppState, project_id: &str) -> Result<LockGuard, AppError> {
    let mut locks = state.deploy_locks.lock().await;
    if locks.contains(project_id) {
        return Err(AppError::BadRequest("deploy already in progress".into()));
    }
    locks.insert(project_id.to_string());
    Ok(LockGuard {
        project_id: project_id.to_string(),
        locks: state.deploy_locks.clone(),
    })
}

struct LockGuard {
    project_id: String,
    locks: std::sync::Arc<tokio::sync::Mutex<std::collections::HashSet<String>>>,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let project_id = self.project_id.clone();
        let locks = self.locks.clone();
        tokio::spawn(async move {
            let mut guard = locks.lock().await;
            guard.remove(&project_id);
        });
    }
}

async fn sync_repo(state: &AppState, project: &Project) -> Result<(), AppError> {
    let app_config = state
        .config
        .github
        .app
        .as_ref()
        .ok_or_else(|| AppError::Config("github app config required".into()))?;
    let installation_id = project
        .installation_id
        .ok_or_else(|| AppError::BadRequest("project missing installation_id".into()))?;
    let repo_full_name = project
        .repo_full_name
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("project missing repo_full_name".into()))?;
    let branch = project
        .branch
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("project missing branch".into()))?;

    let token = github_app_service::exchange_installation_token(
        &state.http,
        app_config,
        installation_id,
    )
    .await?;

    let repo_url = format!(
        "https://x-access-token:{}@github.com/{}.git",
        token, repo_full_name
    );

    let project_root = PathBuf::from(&state.config.projects_root).join(&project.slug);
    let repo_path = project_root.join("repo");

    let user = format!("dana_{}", project.slug);
    let repo_git_dir = repo_path.join(".git");
    if !repo_git_dir.exists() {
        if repo_path.exists() {
            tokio::fs::remove_dir_all(&repo_path).await?;
        }
        run_as_user(
            &user,
            &project_root,
            vec![
                "git".into(),
                "clone".into(),
                repo_url.clone(),
                repo_path.to_string_lossy().to_string(),
            ],
        )
        .await?;
    } else {
        run_as_user(
            &user,
            &repo_path,
            vec![
                "git".into(),
                "remote".into(),
                "set-url".into(),
                "origin".into(),
                repo_url.clone(),
            ],
        )
        .await?;
    }

    run_as_user(
        &user,
        &repo_path,
        vec!["git".into(), "fetch".into(), "origin".into()],
    )
    .await?;

    run_as_user(
        &user,
        &repo_path,
        vec![
            "git".into(),
            "checkout".into(),
            "-B".into(),
            branch.to_string(),
            format!("origin/{}", branch),
        ],
    )
    .await?;

    Ok(())
}

async fn build_project(state: &AppState, project: &Project) -> Result<(), AppError> {
    let user = format!("dana_{}", project.slug);
    let project_root = PathBuf::from(&state.config.projects_root).join(&project.slug);
    let repo_path = project_root.join("repo");

    let has_lockfile = repo_path.join("package-lock.json").exists()
        || repo_path.join("npm-shrinkwrap.json").exists();
    let install_cmd = if has_lockfile {
        vec!["npm".into(), "ci".into()]
    } else {
        vec!["npm".into(), "install".into()]
    };
    run_as_user(&user, &repo_path, install_cmd).await?;
    run_as_user(
        &user,
        &repo_path,
        vec!["npm".into(), "run".into(), "build".into(), "--if-present".into()],
    )
    .await?;
    Ok(())
}

async fn create_release(state: &AppState, project: &Project) -> Result<String, AppError> {
    let release_id = Uuid::new_v4().to_string();
    let project_root = PathBuf::from(&state.config.projects_root).join(&project.slug);
    let release_path = project_root.join("releases").join(&release_id);
    let release_app_path = release_path.join("app");
    let repo_path = project_root.join("repo");

    let user = format!("dana_{}", project.slug);
    run_as_user(
        &user,
        &project_root,
        vec![
            "mkdir".into(),
            "-p".into(),
            release_app_path.to_string_lossy().to_string(),
        ],
    )
    .await?;
    run_as_user(
        &user,
        &project_root,
        vec![
            "cp".into(),
            "-R".into(),
            repo_path.join(".").to_string_lossy().to_string(),
            release_app_path.to_string_lossy().to_string(),
        ],
    )
    .await?;

    let git_dir = release_app_path.join(".git");
    if git_dir.exists() {
        let _ = tokio::fs::remove_dir_all(&git_dir).await;
    }

    let current_path = project_root.join("current");
    if current_path.exists() {
        std::fs::remove_file(&current_path)?;
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&release_path, &current_path)?;

    Ok(release_id)
}

async fn restart_service(slug: &str) -> Result<(), AppError> {
    let service = format!("dana-{}", slug);
    let status = Command::new("systemctl")
        .arg("restart")
        .arg(&service)
        .status()
        .await?;

    if !status.success() {
        return Err(AppError::BadRequest("systemctl restart failed".into()));
    }

    Ok(())
}

async fn verify_health(port: u16) -> Result<(), AppError> {
    for _ in 0..10 {
        if TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(500)).await;
    }

    Err(AppError::BadRequest("health check failed".into()))
}

async fn record_release(
    state: &AppState,
    project: &Project,
    deploy_id: &str,
    release_id: &str,
    commit_sha: &str,
) -> Result<(), AppError> {
    sqlx::query("UPDATE releases SET is_current = 0 WHERE project_id = ?")
        .bind(&project.id)
        .execute(&state.pool)
        .await?;

    let release_path = format!(
        "{}/{}/releases/{}",
        state.config.projects_root, project.slug, release_id
    );

    sqlx::query(
        "INSERT INTO releases (id, project_id, deploy_id, release_id, commit_sha, path, is_current) VALUES (?, ?, ?, ?, ?, ?, 1)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&project.id)
    .bind(deploy_id)
    .bind(release_id)
    .bind(commit_sha)
    .bind(&release_path)
    .execute(&state.pool)
    .await?;

    Ok(())
}

async fn prune_releases(state: &AppState, project: &Project) -> Result<(), AppError> {
    let release_rows = sqlx::query_as::<_, (String, String)>(
        "SELECT id, path FROM releases WHERE project_id = ? ORDER BY created_at DESC",
    )
    .bind(&project.id)
    .fetch_all(&state.pool)
    .await?;

    let keep = state.config.deploy_retention as usize;
    for (index, (release_row_id, path)) in release_rows.into_iter().enumerate() {
        if index < keep {
            continue;
        }
        let _ = tokio::fs::remove_dir_all(&path).await;
        let _ = sqlx::query("DELETE FROM releases WHERE id = ?")
            .bind(release_row_id)
            .execute(&state.pool)
            .await;
    }

    Ok(())
}

async fn fetch_current_release(
    pool: &sqlx::SqlitePool,
    project_id: &str,
) -> Result<Option<(String, String)>, AppError> {
    let row = sqlx::query_as::<_, (String, String)>(
        "SELECT release_id, path FROM releases WHERE project_id = ? AND is_current = 1",
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await?;

    Ok(row)
}

async fn handle_deploy_failure(
    state: &AppState,
    project: &Project,
    deploy_id: &str,
    previous: Option<(String, String)>,
    error: &AppError,
) -> Result<(), AppError> {
    if let Some((release_id, path)) = previous {
        if rollback_release(state, project, &release_id, &path).await.is_ok() {
            return Ok(());
        }
    }

    update_deploy_status(
        &state.pool,
        deploy_id,
        "failed",
        Some(&error.to_string()),
    )
    .await?;
    Ok(())
}

async fn rollback_release(
    state: &AppState,
    project: &Project,
    release_id: &str,
    path: &str,
) -> Result<(), AppError> {
    let project_root = PathBuf::from(&state.config.projects_root).join(&project.slug);
    let current_path = project_root.join("current");
    if current_path.exists() {
        std::fs::remove_file(&current_path)?;
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(path, &current_path)?;

    sqlx::query("UPDATE releases SET is_current = 0 WHERE project_id = ?")
        .bind(&project.id)
        .execute(&state.pool)
        .await?;

    sqlx::query("UPDATE releases SET is_current = 1 WHERE project_id = ? AND release_id = ?")
        .bind(&project.id)
        .bind(release_id)
        .execute(&state.pool)
        .await?;

    restart_service(&project.slug).await?;
    Ok(())
}

async fn update_deploy_status(
    pool: &sqlx::SqlitePool,
    deploy_id: &str,
    status: &str,
    error: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE deploys SET status = ?, error = ?, finished_at = CASE WHEN ? IN ('succeeded','failed') THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') ELSE finished_at END WHERE id = ?",
    )
    .bind(status)
    .bind(error)
    .bind(status)
    .bind(deploy_id)
    .execute(pool)
    .await?;

    Ok(())
}

async fn update_deploy_commit_info(
    pool: &sqlx::SqlitePool,
    deploy_id: &str,
    commit_sha: &str,
    commit_message: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query("UPDATE deploys SET commit_sha = ?, commit_message = ? WHERE id = ?")
        .bind(commit_sha)
        .bind(commit_message)
        .bind(deploy_id)
        .execute(pool)
        .await?;

    Ok(())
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

async fn run_as_user(user: &str, workdir: &Path, args: Vec<String>) -> Result<(), AppError> {
    let status = Command::new("sudo")
        .arg("-u")
        .arg(user)
        .args(args)
        .current_dir(workdir)
        .status()
        .await?;

    if !status.success() {
        return Err(AppError::BadRequest("command failed".into()));
    }

    Ok(())
}

async fn run_as_user_output(
    user: &str,
    workdir: &Path,
    args: Vec<String>,
) -> Result<String, AppError> {
    let output = Command::new("sudo")
        .arg("-u")
        .arg(user)
        .args(args)
        .current_dir(workdir)
        .output()
        .await?;

    if !output.status.success() {
        return Err(AppError::BadRequest("command failed".into()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

async fn get_commit_info(
    state: &AppState,
    project: &Project,
) -> Result<(String, Option<String>), AppError> {
    let user = format!("dana_{}", project.slug);
    let project_root = PathBuf::from(&state.config.projects_root).join(&project.slug);
    let repo_path = project_root.join("repo");

    let sha_output = run_as_user_output(&user, &repo_path, vec![
        "git".into(),
        "rev-parse".into(),
        "HEAD".into(),
    ])
    .await?;
    let commit_sha = sha_output.trim().to_string();

    let message_output = run_as_user_output(&user, &repo_path, vec![
        "git".into(),
        "log".into(),
        "-1".into(),
        "--pretty=%B".into(),
    ])
    .await?;
    let commit_message = message_output.trim().to_string();

    let commit_message = if commit_message.is_empty() {
        None
    } else {
        Some(commit_message)
    };

    Ok((commit_sha, commit_message))
}
