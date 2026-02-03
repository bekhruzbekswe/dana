use crate::{
    core::{error::AppError, state::AppState},
    models::project::Project,
    services::provision_service,
};
use std::path::{Path, PathBuf};
use tokio::process::Command;

pub async fn stop_project(state: &AppState, project: &Project) -> Result<(), AppError> {
    tracing::info!(slug = %project.slug, "stop service");
    stop_service(&project.slug).await?;
    tracing::info!(slug = %project.slug, "disable nginx route");
    disable_nginx_route(state, &project.slug).await?;
    Ok(())
}

pub async fn restart_project(state: &AppState, project: &Project) -> Result<(), AppError> {
    tracing::info!(slug = %project.slug, "render nginx route");
    provision_service::render_nginx_for_project(state, project).await?;
    tracing::info!(slug = %project.slug, "restart service");
    restart_service(&project.slug).await
}

pub async fn delete_project(state: &AppState, project: &Project) -> Result<(), AppError> {
    tracing::info!(slug = %project.slug, "stop service if running");
    stop_service_if_exists(&project.slug).await;
    tracing::info!(slug = %project.slug, "disable nginx route");
    disable_nginx_route(state, &project.slug).await?;
    tracing::info!(slug = %project.slug, "remove systemd unit");
    remove_systemd_unit(state, &project.slug).await?;
    tracing::info!(slug = %project.slug, "delete project directory");
    delete_project_dirs(state, &project.slug).await?;
    tracing::info!(slug = %project.slug, "delete linux user");
    delete_linux_user(&format!("dana_{}", project.slug)).await?;
    Ok(())
}

async fn stop_service(slug: &str) -> Result<(), AppError> {
    let service = format!("dana-{}", slug);
    let output = Command::new("systemctl")
        .arg("stop")
        .arg(&service)
        .output()
        .await?;

    if !output.status.success() {
        tracing::warn!(
            service = %service,
            stdout = %String::from_utf8_lossy(&output.stdout),
            stderr = %String::from_utf8_lossy(&output.stderr),
            "systemctl stop failed"
        );
    }

    Ok(())
}

async fn stop_service_if_exists(slug: &str) {
    let _ = stop_service(slug).await;
}

async fn restart_service(slug: &str) -> Result<(), AppError> {
    let service = format!("dana-{}", slug);
    let output = Command::new("systemctl")
        .arg("restart")
        .arg(&service)
        .output()
        .await?;

    if !output.status.success() {
        return Err(AppError::BadRequest(format!(
            "systemctl restart failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    Ok(())
}

async fn disable_nginx_route(state: &AppState, slug: &str) -> Result<(), AppError> {
    let conf_dir = Path::new(&state.config.nginx_conf_dir);
    let conf_path = conf_dir.join(format!("{}.conf", slug));
    if !conf_path.exists() {
        return Ok(());
    }

    let backup_path = conf_dir.join(format!("{}.conf.bak", slug));
    if backup_path.exists() {
        let _ = std::fs::remove_file(&backup_path);
    }
    std::fs::rename(&conf_path, &backup_path)?;

    let test = Command::new("nginx").arg("-t").output().await?;
    if !test.status.success() {
        std::fs::rename(&backup_path, &conf_path)?;
        return Err(AppError::BadRequest(format!(
            "nginx -t failed: {}",
            String::from_utf8_lossy(&test.stderr)
        )));
    }

    let reload = Command::new("systemctl")
        .arg("reload")
        .arg("nginx")
        .output()
        .await?;

    if !reload.status.success() {
        let _ = std::fs::rename(&backup_path, &conf_path);
        return Err(AppError::BadRequest(format!(
            "nginx reload failed: {}",
            String::from_utf8_lossy(&reload.stderr)
        )));
    }

    let _ = std::fs::remove_file(&backup_path);
    Ok(())
}

async fn remove_systemd_unit(state: &AppState, slug: &str) -> Result<(), AppError> {
    let unit_path = Path::new(&state.config.systemd_unit_dir)
        .join(format!("dana-{}.service", slug));
    if !unit_path.exists() {
        return Ok(());
    }

    std::fs::remove_file(&unit_path)?;

    let output = Command::new("systemctl")
        .arg("daemon-reload")
        .output()
        .await?;

    if !output.status.success() {
        return Err(AppError::BadRequest(format!(
            "systemctl daemon-reload failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    Ok(())
}

async fn delete_project_dirs(state: &AppState, slug: &str) -> Result<(), AppError> {
    let project_root = PathBuf::from(&state.config.projects_root).join(slug);
    if project_root.exists() {
        tokio::fs::remove_dir_all(&project_root).await?;
    }
    Ok(())
}

async fn delete_linux_user(user: &str) -> Result<(), AppError> {
    let status = Command::new("id").arg("-u").arg(user).status().await?;
    if !status.success() {
        return Ok(());
    }

    let status = Command::new("userdel").arg(user).status().await?;
    if !status.success() {
        return Err(AppError::BadRequest("failed to delete linux user".into()));
    }

    Ok(())
}
