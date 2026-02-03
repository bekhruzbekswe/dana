use crate::{
    core::{error::AppError, state::AppState},
    models::project::Project,
};
use std::path::{Path, PathBuf};
use tera::{Context, Tera};
use tokio::process::Command;

pub async fn provision_project(state: &AppState, project: &Project) -> Result<(), AppError> {
    let slug = project.slug.clone();
    let user = format!("dana_{}", slug);
    let project_root = PathBuf::from(&state.config.projects_root).join(&slug);
    let repo_path = project_root.join("repo");
    let releases_path = project_root.join("releases");
    let shared_path = project_root.join("shared");
    let meta_path = project_root.join("meta");
    let env_path = meta_path.join("env");

    tracing::info!(slug = %slug, "ensure linux user");
    ensure_linux_user(&user, &project_root).await?;
    tracing::info!(slug = %slug, "ensure project dirs");
    ensure_project_dirs(&[&repo_path, &releases_path, &shared_path, &meta_path]).await?;
    tracing::info!(slug = %slug, "write env file");
    write_env_file(&env_path, project.port as u16)?;
    tracing::info!(slug = %slug, "chown project");
    chown_project(&user, &project_root).await?;

    tracing::info!(slug = %slug, "render systemd");
    render_systemd(state, &slug, &user, &project_root, &env_path).await?;
    tracing::info!(slug = %slug, "render nginx");
    render_nginx_for_project(state, project).await?;

    Ok(())
}

async fn ensure_linux_user(user: &str, home: &Path) -> Result<(), AppError> {
    let status = Command::new("id")
        .arg("-u")
        .arg(user)
        .status()
        .await?;

    if status.success() {
        return Ok(());
    }

    let status = Command::new("useradd")
        .arg("--system")
        .arg("--create-home")
        .arg("--home-dir")
        .arg(home)
        .arg("--shell")
        .arg("/usr/sbin/nologin")
        .arg(user)
        .status()
        .await?;

    if !status.success() {
        return Err(AppError::BadRequest("failed to create linux user".into()));
    }

    Ok(())
}

async fn ensure_project_dirs(paths: &[&PathBuf]) -> Result<(), AppError> {
    for path in paths {
        tokio::fs::create_dir_all(path).await?;
    }
    Ok(())
}

fn write_env_file(env_path: &Path, port: u16) -> Result<(), AppError> {
    let contents = format!("PORT={}\n", port);
    std::fs::write(env_path, contents)?;
    Ok(())
}

async fn chown_project(user: &str, project_root: &Path) -> Result<(), AppError> {
    let status = Command::new("chown")
        .arg("-R")
        .arg(format!("{}:{}", user, user))
        .arg(project_root)
        .status()
        .await?;

    if !status.success() {
        return Err(AppError::BadRequest("failed to chown project".into()));
    }

    Ok(())
}

async fn render_systemd(
    state: &AppState,
    slug: &str,
    user: &str,
    project_root: &Path,
    env_path: &Path,
) -> Result<(), AppError> {
    let service_name = format!("dana-{}", slug);
    let unit_path = Path::new(&state.config.systemd_unit_dir)
        .join(format!("{}.service", service_name));
    let temp_path = unit_path.with_extension("service.tmp");

    let mut context = Context::new();
    context.insert("slug", slug);
    context.insert("user", user);
    context.insert("current_path", &project_root.join("current").to_string_lossy());
    context.insert("env_path", &env_path.to_string_lossy());
    context.insert("shared_path", &project_root.join("shared").to_string_lossy());
    context.insert("repo_path", &project_root.join("repo").to_string_lossy());
    context.insert("releases_path", &project_root.join("releases").to_string_lossy());
    context.insert("cpu_quota", "25%");
    context.insert("memory_max", "512M");
    context.insert("tasks_max", "128");

    let tera = Tera::new("templates/**/*")
        .map_err(|_| AppError::Config("failed to load templates".into()))?;
    let rendered = tera
        .render("systemd.service.tera", &context)
        .map_err(|_| AppError::Config("failed to render systemd template".into()))?;

    std::fs::create_dir_all(&state.config.systemd_unit_dir)?;
    std::fs::write(&temp_path, rendered)?;
    std::fs::rename(&temp_path, &unit_path)?;

    let status = Command::new("systemctl")
        .arg("daemon-reload")
        .status()
        .await?;

    if !status.success() {
        return Err(AppError::BadRequest("systemctl daemon-reload failed".into()));
    }

    Ok(())
}

pub async fn render_nginx_for_project(
    state: &AppState,
    project: &Project,
) -> Result<(), AppError> {
    let conf_dir = Path::new(&state.config.nginx_conf_dir);
    let conf_path = conf_dir.join(format!("{}.conf", project.slug));
    let temp_path = conf_dir.join(format!("{}.conf.tmp", project.slug));
    let backup_path = conf_dir.join(format!("{}.conf.bak", project.slug));

    ensure_nginx_include(conf_dir)?;

    let mut context = Context::new();
    context.insert("hostname", &project.hostname);
    context.insert("port", &project.port);

    let tera = Tera::new("templates/**/*")
        .map_err(|_| AppError::Config("failed to load templates".into()))?;
    let rendered = tera
        .render("nginx.conf.tera", &context)
        .map_err(|_| AppError::Config("failed to render nginx template".into()))?;

    std::fs::create_dir_all(conf_dir)?;
    std::fs::write(&temp_path, rendered)?;

    if conf_path.exists() {
        std::fs::copy(&conf_path, &backup_path)?;
    }

    std::fs::rename(&temp_path, &conf_path)?;

    let test = Command::new("nginx").arg("-t").status().await?;
    if !test.success() {
        if backup_path.exists() {
            std::fs::rename(&backup_path, &conf_path)?;
        }
        return Err(AppError::BadRequest("nginx -t failed".into()));
    }

    let reload = Command::new("systemctl")
        .arg("reload")
        .arg("nginx")
        .status()
        .await?;

    if !reload.success() {
        return Err(AppError::BadRequest("nginx reload failed".into()));
    }

    if backup_path.exists() {
        let _ = std::fs::remove_file(&backup_path);
    }

    Ok(())
}

fn ensure_nginx_include(conf_dir: &Path) -> Result<(), AppError> {
    if let Some(parent) = conf_dir.parent() {
        let include_path = parent.join("dana.conf");
        let include_line = format!("include {}/{}.conf;\n", conf_dir.display(), "*");
        if include_path.exists() {
            let contents = std::fs::read_to_string(&include_path)?;
            if !contents.contains(&include_line) {
                let updated = format!("{}{}", contents, include_line);
                std::fs::write(include_path, updated)?;
            }
        } else {
            std::fs::write(include_path, include_line)?;
        }
    }

    Ok(())
}
