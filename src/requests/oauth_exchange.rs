use crate::core::error::AppError;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct OAuthExchangeRequest {
    pub code: String,
}

impl OAuthExchangeRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.code.trim().is_empty() {
            return Err(AppError::BadRequest("missing auth code".into()));
        }
        Ok(())
    }
}
