use serde::Serialize;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub github_user_id: i64,
    pub email: Option<String>,
    pub username: String,
    pub is_admin: bool,
    pub installation_id: Option<i64>,
    pub avatar_url: Option<String>,
    pub created_at: String,
}
