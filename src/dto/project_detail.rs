use serde::Serialize;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DeploySummary {
    pub id: String,
    pub status: String,
    pub commit_sha: Option<String>,
    pub commit_message: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ReleaseSummary {
    pub id: String,
    pub release_id: String,
    pub deploy_id: String,
    pub commit_sha: Option<String>,
    pub path: String,
    pub created_at: String,
    pub is_current: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectLogsResponse {
    pub logs: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectStatusResponse {
    pub status: String,
}
