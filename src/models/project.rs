use serde::Serialize;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Project {
    pub id: String,
    pub owner_user_id: String,
    pub slug: String,
    pub repo_full_name: Option<String>,
    pub repo_id: Option<i64>,
    pub branch: Option<String>,
    pub subdomain: String,
    pub hostname: String,
    pub port: i64,
    pub status: String,
    pub installation_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    pub approved_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminProjectUpdateResponse {
    pub deleted: bool,
    pub project: Option<Project>,
}
