use crate::{
    controllers::auth_controller, controllers::dev_controller, controllers::github_controller,
    controllers::health_controller, controllers::project_controller, controllers::repo_controller,
    controllers::user_controller, core::state::AppState,
};
use axum::{
    routing::{get, patch, post},
    Router,
};

pub fn app_router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health_controller::health))
        .route("/dev/oauth", get(dev_controller::oauth_landing))
        .route(
            "/v1/oauth/github/start",
            get(auth_controller::start_github_oauth),
        )
        .route(
            "/v1/oauth/github/callback",
            get(auth_controller::github_oauth_callback),
        )
        .route(
            "/v1/oauth/exchange",
            post(auth_controller::exchange_oauth_code),
        )
        .route("/v1/me", get(user_controller::me))
        .route(
            "/v1/github/install/start",
            get(github_controller::start_install),
        )
        .route(
            "/v1/github/install/url",
            get(github_controller::install_url),
        )
        .route(
            "/v1/github/install/callback",
            get(github_controller::install_callback),
        )
        .route("/v1/github/repos", get(github_controller::list_repos))
        .route(
            "/v1/projects",
            get(project_controller::list_projects).post(project_controller::create_project),
        )
        .route("/v1/projects/:id", get(project_controller::get_project))
        .route(
            "/v1/projects/:id/deploys",
            get(project_controller::list_project_deploys),
        )
        .route(
            "/v1/projects/:id/releases",
            get(project_controller::list_project_releases),
        )
        .route(
            "/v1/projects/:id/logs",
            get(project_controller::get_project_logs),
        )
        .route(
            "/v1/projects/:id/status",
            get(project_controller::get_project_status),
        )
        .route(
            "/v1/admin/projects",
            get(project_controller::list_pending_projects),
        )
        .route(
            "/v1/admin/projects/:id",
            patch(project_controller::update_project_status),
        )
        .route(
            "/v1/projects/:id/github",
            patch(repo_controller::link_github_installation),
        )
}
