use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ProjectPublic {
    pub id: String,
    pub slug: String,
    pub repo_full_name: Option<String>,
    pub branch: Option<String>,
    pub subdomain: String,
    pub hostname: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub approved_at: Option<String>,
}
