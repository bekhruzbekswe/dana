use crate::core::error::AppError;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct AdminProjectUpdateRequest {
    pub status: String,
}

impl AdminProjectUpdateRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        match self.status.as_str() {
            "pending" | "active" | "rejected" | "blocked" => Ok(()),
            _ => Err(AppError::BadRequest(
                "status must be pending, active, rejected, or blocked".into(),
            )),
        }
    }
}
