mod core;
mod controllers;
mod dto;
mod models;
mod requests;
mod routes;
mod services;

use core::{config::Config, db, error::AppError, state::AppState};
use services::job_service;
use std::{collections::HashSet, sync::Arc};
use tokio::sync::Mutex;
use std::net::SocketAddr;
use tower_http::{cors::{Any, CorsLayer}, trace::TraceLayer};

#[tokio::main]
async fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let config = Config::load()?;
    config.validate()?;

    let pool = db::connect(&config).await?;
    db::migrate(&pool).await?;

    let state = AppState {
        config: config.clone(),
        pool,
        http: reqwest::Client::new(),
        deploy_locks: Arc::new(Mutex::new(HashSet::new())),
    };

    job_service::start_worker(state.clone());

    let cors = build_cors(&config);
    let app = routes::app_router()
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state);

    let addr = SocketAddr::new(config.bind_addr, config.bind_port);
    tracing::info!(%addr, "danad listening");

    axum::serve(tokio::net::TcpListener::bind(addr).await?, app).await?;

    Ok(())
}

fn build_cors(config: &Config) -> CorsLayer {
    let mut cors = CorsLayer::new()
        .allow_methods(Any)
        .allow_headers([http::header::AUTHORIZATION, http::header::CONTENT_TYPE]);

    if config
        .cors_allowed_origins
        .iter()
        .any(|origin| origin == "*")
    {
        cors = cors.allow_origin(Any);
    } else {
        let origins: Vec<http::HeaderValue> = config
            .cors_allowed_origins
            .iter()
            .filter_map(|origin| origin.parse().ok())
            .collect();
        cors = cors.allow_origin(origins);
    }

    cors
}
