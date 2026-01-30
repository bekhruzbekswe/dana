# Code Walkthrough (Single Responsibility)

This document explains what each file does, why it exists, and what each function is responsible for. The goal is one concern per file and a narrow, explicit job per function.

## src/main.rs
- Purpose: Application entrypoint. It wires together configuration, database, HTTP state, and routes.
- Why it exists: Keeps startup orchestration centralized so other modules stay focused on their own responsibilities.

Functions:
- `main`: Bootstraps tracing, loads and validates config, opens the database, runs migrations, builds shared state, mounts routes, and starts the HTTP server.

## src/core/config.rs
- Purpose: Configuration schema, loading, and validation.
- Why it exists: Isolates config concerns from the rest of the app and ensures startup fails fast on invalid settings.

Types:
- `Config`: Root application config with fields needed at runtime.
- `GithubConfig`: Nested config for GitHub integration.
- `GithubOAuthConfig`: Settings needed for the OAuth login flow.
- `GithubAppConfig`: Settings needed for GitHub App auth and webhooks.

Functions:
- `Config::load`: Reads a TOML file into `Config`.
- `Config::validate`: Ensures required fields are non-empty and consistent.
- `config_path`: Resolves the config file path from args/env/defaults.

## src/core/db.rs
- Purpose: Database connection setup and migrations.
- Why it exists: DB wiring is separate from business logic and route handlers.

Functions:
- `connect`: Creates a SQLite pool, ensures the DB path exists, enables foreign keys.
- `migrate`: Runs SQLx migrations from `migrations/`.
- `ensure_sqlite_path`: Creates parent directories and DB file for local dev.

## src/core/error.rs
- Purpose: Central error type and HTTP response mapping.
- Why it exists: Keeps error handling consistent across modules.

Types:
- `AppError`: Enumerates error sources (config, validation, auth, DB, HTTP).
- `ErrorResponse`: Stable JSON payload for API errors.

Trait impls:
- `IntoResponse for AppError`: Translates internal errors into HTTP responses.

## src/core/state.rs
- Purpose: Shared application state for request handlers.
- Why it exists: Provides a single struct that can be cloned into Axum handlers.

Types:
- `AppState`: Holds config, DB pool, and HTTP client.

## src/models/user.rs
- Purpose: Active-record style model for users.
- Why it exists: Represents the persistent user record and response shape.

Types:
- `User`: DB-backed user record shape used for responses.

## src/models/project_status.rs
- Purpose: Model enum for project lifecycle.
- Why it exists: Keeps the status set centralized and aligned to DB values.

Types:
- `ProjectStatus`: Enum that matches DB values for project lifecycle.

## src/models/project.rs
- Purpose: Active-record style model for projects and admin update responses.
- Why it exists: Keeps the DB-backed project shape centralized.

Types:
- `Project`: Project record shape used for responses.
- `AdminProjectUpdateResponse`: Response payload for admin status changes.

## src/dto/new_user.rs
- Purpose: Data transfer object for user creation.
- Why it exists: Separates insert payloads from domain models and HTTP request types.

Types:
- `NewUser`: Insert payload for a new user; not exposed over the API.

## src/dto/github_user.rs
- Purpose: GitHub API DTO.
- Why it exists: Keeps external API shapes separate from internal models.

Types:
- `GithubUser`: GitHub API user shape used during OAuth.

## src/requests/oauth.rs
- Purpose: HTTP request payloads and validation for OAuth endpoints.
- Why it exists: In Laravel-like flow, requests own input validation.

Types:
- `OAuthCallbackQuery`: Query params returned by GitHub OAuth callback.

Functions:
- `OAuthCallbackQuery::validate`: Ensures required fields are present.

## src/requests/create_project.rs
- Purpose: Project request payload and validation.
- Why it exists: Owns validation for project request inputs.

Types:
- `CreateProjectRequest`: Request body for `POST /v1/projects`.

Functions:
- `CreateProjectRequest::validate`: Validates subdomain and optional repo/branch fields.

## src/requests/admin_project_update.rs
- Purpose: Admin status update payload and validation.
- Why it exists: Ensures admin PATCH input is constrained to allowed values.

Types:
- `AdminProjectUpdateRequest`: Request body for `PATCH /v1/admin/projects/:id`.

Functions:
- `AdminProjectUpdateRequest::validate`: Ensures status is `active` or `rejected`.

## src/requests/github_link.rs
- Purpose: GitHub App linking payload and validation.
- Why it exists: Ensures installation and repo identifiers are present and valid.

Types:
- `GithubLinkRequest`: Request body for linking a project to a GitHub App installation.

Functions:
- `GithubLinkRequest::validate`: Ensures installation id and repo id are positive and name is non-empty.

## src/services/auth_service.rs
- Purpose: Auth-related business logic (OAuth exchange, GitHub API calls, user persistence).
- Why it exists: Separates orchestration (controllers) from reusable business operations.

Functions:
- `build_oauth_redirect`: Generates OAuth state and authorization URL.
- `exchange_code`: Exchanges OAuth code for GitHub access token.
- `fetch_github_user`: Loads the GitHub user profile and optional primary email.
- `upsert_user`: Ensures a user exists in the DB and updates username/email.

## src/services/user_service.rs
- Purpose: Request-time user/admin resolution.
- Why it exists: Centralizes access control checks for controllers.

Functions:
- `require_user`: Resolves user from `x-user-id` header.
- `require_admin`: Ensures user is admin.

## src/services/project_service.rs
- Purpose: Project reservation and admin status business logic.
- Why it exists: Keeps DB writes and port allocation out of controllers.

Functions:
- `create_project`: Reserves subdomain+port, inserts pending project, returns record.
- `list_pending_projects`: Lists pending projects.
- `update_project_status`: Approves or rejects projects; deletes on reject.
- `link_github_installation`: Stores GitHub App installation and repo identifiers for a project.

## src/services/provision_service.rs
- Purpose: System provisioning for approved projects.
- Why it exists: Encapsulates OS-level setup for users, directories, and service configs.

Functions:
- `provision_project`: Creates Linux user, project directories, env file, systemd unit, and nginx config.

## src/services/github_app_service.rs
- Purpose: GitHub App authentication and token exchange.
- Why it exists: Encapsulates JWT signing and installation token exchange.

Functions:
- `create_app_jwt`: Signs a short-lived GitHub App JWT.
- `exchange_installation_token`: Exchanges installation id for access token.

## src/services/deploy_service.rs
- Purpose: Deploy pipeline runner and release management.
- Why it exists: Keeps the multi-step deploy workflow out of controllers.

Functions:
- `enqueue_deploy`: Creates a deploy record and spawns a background task.
## templates/systemd.service.tera
- Purpose: systemd unit template for project services.
- Why it exists: Keeps service definitions declarative and versioned.

## templates/nginx.conf.tera
- Purpose: Nginx virtual host template for project routing.
- Why it exists: Keeps proxy configuration declarative and versioned.

## src/controllers/health_controller.rs
- Purpose: HTTP handler for health checks.
- Why it exists: Keeps HTTP-specific response shaping isolated.

Functions:
- `health`: Returns a static status payload.

## src/controllers/auth_controller.rs
- Purpose: HTTP handlers for auth endpoints.
- Why it exists: Orchestrates request parsing, cookie handling, and service calls without embedding business logic.

Functions:
- `start_github_oauth`: Creates cookie and redirect using service output.
- `github_oauth_callback`: Validates request, checks state, and orchestrates service calls.

## src/controllers/project_controller.rs
- Purpose: HTTP handlers for project request and admin actions.
- Why it exists: Orchestrates request parsing, admin checks, and service calls.

Functions:
- `create_project`: Validates request and creates a pending project.
- `list_pending_projects`: Returns pending projects for admins.
- `update_project_status`: Approves or rejects a project.

## src/controllers/repo_controller.rs
- Purpose: HTTP handlers for GitHub App linking.
- Why it exists: Keeps linking orchestration separate from project CRUD.

Functions:
- `link_github_installation`: Validates request, checks ownership, stores installation and repo identifiers.

## src/controllers/dev_controller.rs
- Purpose: Local-only helpers to manually trigger OAuth flow.
- Why it exists: Simplifies manual testing without a frontend.

Functions:
- `oauth_landing`: HTML page linking to GitHub OAuth start.

## src/routes/mod.rs
- Purpose: Route grouping and router composition.
- Why it exists: Keeps the top-level route tree clean and centralized.

Functions:
- `app_router`: Returns the Axum router with all mounted routes.

## migrations/001_init.sql
- Purpose: Database schema for v1.
- Why it exists: Defines the persistent state layout in a migration.

## config/danad.toml.example
- Purpose: Example configuration.
- Why it exists: Documents the minimum configuration required for the server to run.

## Cargo.toml
- Purpose: Rust crate metadata and dependencies.
- Why it exists: Declares runtime and feature dependencies for Axum, SQLx, reqwest, etc.

## DESIGN_SPEC.md
- Purpose: Product and system spec for Dana v1.
- Why it exists: Source of truth for behavior and API surface.

## AGENT.md
- Purpose: Build instructions and phased plan.
- Why it exists: Enforces order of implementation and repo scope.

## src/services/auth_code_service.rs
- Purpose: One-time auth code issuance and exchange.
- Why it exists: Implements OAuth code exchange for JWT issuance.

Functions:
- `create_auth_code`: Stores a short-lived auth code tied to a user.
- `exchange_auth_code`: Validates and consumes an auth code.

## src/services/jwt_service.rs
- Purpose: JWT issuance and verification.
- Why it exists: Centralizes token creation and validation logic.

Functions:
- `issue_token`: Signs JWTs with configured issuer and TTL.
- `verify_token`: Validates JWT signature and issuer.

## src/services/github_install_service.rs
- Purpose: GitHub App install state tracking.
- Why it exists: Associates GitHub App installations with users securely.

Functions:
- `create_install_state`: Generates a short-lived state token.
- `consume_install_state`: Validates and consumes state token.

## src/controllers/github_controller.rs
- Purpose: GitHub App install flow and repo listing endpoints.
- Why it exists: Keeps GitHub App integration endpoints together.

Functions:
- `start_install`: Redirects to GitHub App install URL.
- `install_callback`: Stores installation id and redirects back to frontend.
- `list_repos`: Lists repositories for the installed GitHub App.

## src/controllers/user_controller.rs
- Purpose: Authenticated user endpoint.
- Why it exists: Provides `/v1/me` for frontend auth state.

Functions:
- `me`: Returns current authenticated user.

## migrations/002_auth.sql
- Purpose: Auth code + GitHub install state tables and user installation id.
- Why it exists: Stores short-lived auth codes and install states safely.
