use crate::core::error::AppError;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct GithubLinkRequest {
    pub installation_id: i64,
    pub repo_id: i64,
    pub repo_full_name: String,
}

impl GithubLinkRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.installation_id <= 0 {
            return Err(AppError::BadRequest(
                "installation_id must be positive".into(),
            ));
        }

        if self.repo_id <= 0 {
            return Err(AppError::BadRequest("repo_id must be positive".into()));
        }

        if self.repo_full_name.trim().is_empty() {
            return Err(AppError::BadRequest(
                "repo_full_name cannot be empty".into(),
            ));
        }

        Ok(())
    }
}
