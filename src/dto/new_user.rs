#[derive(Debug, Clone)]
pub struct NewUser {
    pub id: String,
    pub github_user_id: i64,
    pub email: Option<String>,
    pub username: String,
}
