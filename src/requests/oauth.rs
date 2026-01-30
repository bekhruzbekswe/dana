use crate::core::error::AppError;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct OAuthCallbackQuery {
    pub code: String,
    pub state: String,
}

impl OAuthCallbackQuery {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.code.trim().is_empty() {
            return Err(AppError::BadRequest("missing oauth code".into()));
        }

        if self.state.trim().is_empty() {
            return Err(AppError::BadRequest("missing oauth state".into()));
        }

        Ok(())
    }
}
