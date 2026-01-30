use crate::core::error::AppError;
use serde::Deserialize;
use std::{env, fs, net::IpAddr, path::PathBuf};

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub base_domain: String,
    pub bind_addr: IpAddr,
    pub bind_port: u16,
    pub database_url: String,
    pub projects_root: String,
    pub port_range_start: u16,
    pub port_range_end: u16,
    pub deploy_retention: u16,
    pub systemd_unit_dir: String,
    pub nginx_conf_dir: String,
    pub frontend_base_url: String,
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub jwt_ttl_seconds: i64,
    pub cors_allowed_origins: Vec<String>,
    pub enable_provisioning: bool,
    pub enable_deploy: bool,
    pub github: GithubConfig,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GithubConfig {
    pub oauth: GithubOAuthConfig,
    pub app: Option<GithubAppConfig>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GithubOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub callback_url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GithubAppConfig {
    pub app_id: String,
    pub app_slug: String,
    pub private_key_path: String,
    pub webhook_secret: String,
}

impl Config {
    pub fn load() -> Result<Self, AppError> {
        let path = config_path()?;
        let contents = fs::read_to_string(&path)?;
        let config: Config = toml::from_str(&contents)?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if self.base_domain.trim().is_empty() {
            return Err(AppError::Config("base_domain is required".into()));
        }

        if self.bind_port == 0 {
            return Err(AppError::Config("bind_port must be non-zero".into()));
        }

        if self.database_url.trim().is_empty() {
            return Err(AppError::Config("database_url is required".into()));
        }

        if self.projects_root.trim().is_empty() {
            return Err(AppError::Config("projects_root is required".into()));
        }

        if self.port_range_start == 0 || self.port_range_end == 0 {
            return Err(AppError::Config("port range must be non-zero".into()));
        }

        if self.port_range_start >= self.port_range_end {
            return Err(AppError::Config(
                "port_range_start must be less than port_range_end".into(),
            ));
        }

        if self.deploy_retention == 0 {
            return Err(AppError::Config("deploy_retention must be positive".into()));
        }

        if self.systemd_unit_dir.trim().is_empty() {
            return Err(AppError::Config("systemd_unit_dir is required".into()));
        }

        if self.nginx_conf_dir.trim().is_empty() {
            return Err(AppError::Config("nginx_conf_dir is required".into()));
        }

        if self.frontend_base_url.trim().is_empty() {
            return Err(AppError::Config("frontend_base_url is required".into()));
        }

        if self.jwt_secret.trim().is_empty() {
            return Err(AppError::Config("jwt_secret is required".into()));
        }

        if self.jwt_issuer.trim().is_empty() {
            return Err(AppError::Config("jwt_issuer is required".into()));
        }

        if self.jwt_ttl_seconds <= 0 {
            return Err(AppError::Config("jwt_ttl_seconds must be positive".into()));
        }

        if self.cors_allowed_origins.is_empty() {
            return Err(AppError::Config("cors_allowed_origins is required".into()));
        }

        let oauth = &self.github.oauth;
        if oauth.client_id.trim().is_empty() {
            return Err(AppError::Config("github.oauth.client_id is required".into()));
        }

        if oauth.client_secret.trim().is_empty() {
            return Err(AppError::Config(
                "github.oauth.client_secret is required".into(),
            ));
        }

        if oauth.callback_url.trim().is_empty() {
            return Err(AppError::Config(
                "github.oauth.callback_url is required".into(),
            ));
        }

        if let Some(app) = &self.github.app {
            if app.app_slug.trim().is_empty() {
                return Err(AppError::Config("github.app.app_slug is required".into()));
            }
        }

        Ok(())
    }
}

fn config_path() -> Result<PathBuf, AppError> {
    let mut args = env::args().skip(1);
    let mut path: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        if arg == "--config" {
            if let Some(value) = args.next() {
                path = Some(PathBuf::from(value));
            }
        }
    }

    if path.is_none() {
        if let Ok(env_path) = env::var("DANAD_CONFIG") {
            if !env_path.trim().is_empty() {
                path = Some(PathBuf::from(env_path));
            }
        }
    }

    Ok(path.unwrap_or_else(|| PathBuf::from("config/danad.toml")))
}
