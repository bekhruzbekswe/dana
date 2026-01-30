use crate::{
    core::{error::AppError, state::AppState},
    services::user_service,
};
use axum::{extract::State, http::HeaderMap, Json};

pub async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<crate::models::user::User>, AppError> {
    let user = user_service::require_user(&state.pool, &state.config, &headers).await?;
    Ok(Json(user))
}
