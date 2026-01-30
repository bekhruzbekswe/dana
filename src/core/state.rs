use crate::core::config::Config;
use std::{collections::HashSet, sync::Arc};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub pool: sqlx::SqlitePool,
    pub http: reqwest::Client,
    pub deploy_locks: Arc<Mutex<HashSet<String>>>,
}
