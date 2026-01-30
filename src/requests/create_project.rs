use crate::core::error::AppError;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProjectRequest {
    pub subdomain: String,
    pub repo_full_name: Option<String>,
    pub repo_id: Option<i64>,
    pub branch: Option<String>,
}

impl CreateProjectRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        validate_subdomain(&self.subdomain)?;

        if let Some(repo_full_name) = &self.repo_full_name {
            if repo_full_name.trim().is_empty() {
                return Err(AppError::BadRequest(
                    "repo_full_name cannot be empty".into(),
                ));
            }
        }

        if let Some(branch) = &self.branch {
            if branch.trim().is_empty() {
                return Err(AppError::BadRequest("branch cannot be empty".into()));
            }
        }

        Ok(())
    }
}

fn validate_subdomain(subdomain: &str) -> Result<(), AppError> {
    let subdomain = subdomain.trim();

    if subdomain.len() < 3 || subdomain.len() > 63 {
        return Err(AppError::BadRequest(
            "subdomain must be 3-63 characters".into(),
        ));
    }

    let mut chars = subdomain.chars();
    let first = chars.next().unwrap_or(' ');
    let last = subdomain.chars().last().unwrap_or(' ');

    if !is_alnum_lower(first) || !is_alnum_lower(last) {
        return Err(AppError::BadRequest(
            "subdomain must start and end with a lowercase letter or digit".into(),
        ));
    }

    for ch in subdomain.chars() {
        if !(is_alnum_lower(ch) || ch == '-') {
            return Err(AppError::BadRequest(
                "subdomain may only contain lowercase letters, digits, or hyphens".into(),
            ));
        }
    }

    Ok(())
}

fn is_alnum_lower(ch: char) -> bool {
    ch.is_ascii_lowercase() || ch.is_ascii_digit()
}
