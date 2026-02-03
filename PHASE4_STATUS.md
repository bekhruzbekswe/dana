# Phase 4 Status and Direction (Docker Dev)

Date: 2026-01-31

## What changed since the last commit (danad)
- Migrated to a single baseline SQLite migration to avoid the projects_old foreign key issue.
  - Replaced migrations 001-006 with `migrations/001_baseline.sql`.
- Docker DB storage switched to a named volume so the DB lives in the container volume (no host bind).
  - `docker/docker-compose.yml` now uses `dana-data` for `/srv/dana`.
- Deploy repo sync is now resilient when `/srv/dana/projects/<slug>/repo` exists but is not a git repo.
  - If `.git` is missing, the dir is deleted and recloned.
- Build step now falls back to `npm install` when no lockfile is present.
  - Uses `npm ci` only when `package-lock.json` or `npm-shrinkwrap.json` exists.
- Release creation now makes the release directory as the project user.
  - Fixes permission errors during `cp` into releases.
- Nginx include shim is created so `/etc/nginx/conf.d/dana/*.conf` is actually loaded.
  - New `/etc/nginx/conf.d/dana.conf` is written during provisioning.

## Agent handoff guide (read this first)

This document supplements `AGENT.md` and `DESIGN_SPEC.md` with current state,
the Docker development setup, and the exact issues we already fixed. The goal
is to let a new agent continue without re-discovering prior pitfalls.

### Key repo layout (danad)
- `src/` API, services, jobs, deploy/provision logic.
- `templates/` systemd + nginx templates.
- `migrations/001_baseline.sql` single canonical schema.
- `docker/` Dockerfile, compose, entrypoint, systemd/journalctl shims.
- `config/danad.toml` dev config used in Docker.

### Docker dev environment (macOS)
- Compose file: `docker/docker-compose.yml`.
- DB location: Docker named volume `dana-data` mounted at `/srv/dana`.
- Nginx exposed to host: `8081` (container port 80).
- API exposed to host: `8080` (container port 8080).
- Systemd is shimmed: `docker/systemctl` and `docker/journalctl` are stubs.

### Known pitfalls (already fixed)
- SQLite migration 004 renamed `projects` → `projects_old`, causing FK drift.
  - Fixed by consolidating migrations into `001_baseline.sql`.
- Nginx configs in `/etc/nginx/conf.d/dana/*.conf` were ignored.
  - Fixed by writing `/etc/nginx/conf.d/dana.conf` include shim.
- Repo sync failed if `repo/` existed without `.git`.
  - Fixed by deleting and recloning when `.git` missing.
- `npm ci` failed without lockfile.
  - Fixed by falling back to `npm install` when no lockfile exists.
- Release dir permissions caused `cp` failures.
  - Fixed by creating release dir as `dana_<slug>` user.

## Docker vs Linux (Pi) behavior drift

What is identical:
- Provisioning sequence (user, dirs, env, systemd unit render, nginx render).
- Deploy runner flow (fetch/checkout, build, release, restart, verify).
- SQLite schema and job queue behavior.

What differs in Docker:
- `systemd` is shimmed, so restart/status checks are simulated and do not reflect actual process state.
- Nginx default site exists in the Debian image; we need the explicit include shim to load per-project configs.
- The DB is stored in a Docker volume instead of a Pi filesystem path.
- Ports are host-mapped (nginx on host `8081`), so testing uses `http://<sub>.example.com:8081`.

What will differ on Raspberry Pi (expected Linux behavior):
- Real `systemd` lifecycle (restart/status/journalctl real output).
- Nginx default site should be removed/disabled; `conf.d` should include project configs directly.
- Direct host DNS, no port mapping.

## End-to-end check (Docker)

Expected working hostnames (for base domain `example.com`):
- `test.example.com` (project)
- `api.example.com` (danad)

Host mapping:
```
127.0.0.1 test.example.com
127.0.0.1 api.example.com
```

Test commands:
```
curl -H "Host: test.example.com" http://127.0.0.1:8081
curl -H "Host: api.example.com" http://127.0.0.1:8081/v1/me
```

## Current functionality status

Working (confirmed end-to-end in Docker):
- OAuth login and JWT issuance.
- GitHub App installation linking to user.
- Project request and admin approval.
- Provisioning (user, directories, env file, systemd + nginx config render).
- Job queue and worker execution.
- Deploy runner: git fetch/checkout, build, release, restart, health check, retention.
- Nginx routing by hostname to project port (via include shim).

Partially implemented / needs attention:
- `pending` / `rejected` / `blocked` status behaviors are minimal (mostly DB only).
- Reject/cleanup on pending requests and active projects is not implemented.
- Block/suspend should stop systemd + nginx without deleting data.
- Auto-deploy on push (webhook flow) not implemented yet.
- Single-project view in dana-web (deploys, releases, logs, status) not implemented.
- More explicit error logs for build/deploy steps (npm/git/systemd) would help operator UX.

## API surface touchpoints (current)

Relevant endpoints in `DESIGN_SPEC.md`:
- User: `GET /v1/me`, `POST /v1/projects`, `GET /v1/projects`, `GET /v1/projects/:id`
- Admin: `GET /v1/admin/projects?status=pending`, `PATCH /v1/admin/projects/:id`
- Admin deploy/rollback (exists in spec; verify implemented):
  - `POST /v1/admin/projects/:id/deploy`
  - `POST /v1/admin/projects/:id/rollback`

Notes:
- Approving a project enqueues a `provision_deploy` job.
- Status changes currently only update DB; system effects are pending.

## Phase 4 completion checklist

Completed:
- Provision + deploy pipeline on approval.
- Nginx + systemd provisioning.
- Releases + retention + health check.

Remaining to fully close Phase 4:
- Implement full status transitions with correct system effects.
- Clean delete and soft delete semantics defined and implemented.
- Confirm `systemd` and `nginx` behavior on Pi without the Docker shim.

## Database schema notes

Baseline schema is in `migrations/001_baseline.sql` and includes:
- `users`, `projects`, `env_vars`, `deploys`, `releases`, `auth_codes`, `github_install_states`, `jobs`.
- `projects.status` uses: `pending | active | rejected | blocked`.
- No soft-delete field yet; recommend adding `deleted_at` or `archived_at`.

## Status transition rules (proposed)

1) `pending` → `active`
   - Provision + first deploy (current behavior).

2) `pending` → `rejected`
   - Soft delete in DB (release subdomain + port).
   - No filesystem cleanup needed (project not provisioned yet).

3) `active` → `blocked`
   - Stop systemd service.
   - Disable nginx route (remove/disable conf).
   - Keep data, repos, releases intact.
   - No auto-deploy triggers.

4) `active` → `rejected`
   - Soft delete in DB (release subdomain + port).
   - Full cleanup: remove project dirs, linux user, systemd unit, nginx config.

5) `active` → `pending`
   - Keep current service running.
   - Disable auto-deploy triggers.
   - Keep nginx config intact.

Implementation notes:
- `blocked` should be reversible without data loss.
- `rejected` should free subdomain and port for reuse.
- `pending` should never trigger deploy actions.

## Next development direction

Priority 1: Status transition handlers
- Implement lifecycle actions for `blocked`, `rejected`, `pending` transitions.
- Add helper functions for stop/remove systemd units and nginx configs.
- Add soft-delete fields to `projects` (e.g., `deleted_at`, `deleted_by_status`) or reuse `status` + timestamps.
 - Ensure `rejected` can be applied to both `pending` and `active` projects with correct cleanup.

Priority 2: Webhook auto-deploy (Phase 5)
- Implement GitHub webhook verification and enqueue deploy jobs.
- Enforce branch match and project status (only `active`).

Priority 3: Project detail view (dana-web)
- Add UI for project detail: deploy history, logs, status, and recent releases.
- Add API endpoints for logs + status and wire them in UI.

Suggested minimal endpoints for project detail:
- `GET /v1/projects/:id` (already exists)
- `GET /v1/projects/:id/deploys`
- `GET /v1/projects/:id/releases`
- `GET /v1/projects/:id/logs?lines=200`
- `GET /v1/projects/:id/status`

Priority 4: Operator UX and observability
- Improve error details for build, git, systemd, nginx actions.
- Add structured logging for each deploy step with durations.

## Suggested Pi hardening adjustments (post-Docker)
- Disable default nginx site and ensure `/etc/nginx/conf.d/*.conf` includes project configs directly.
- Verify `systemd` unit hardening and resource limits on Pi.
- Replace Docker shim with real `systemctl` and `journalctl`.

## Known open questions

- What is the exact policy for moving `active` → `pending`? (keep service running vs stop?)
- Should `blocked` remove nginx config or just 503? (current proposal is remove/disable)
- Should `rejected` be a separate state from `deleted_at`? (soft delete model)
- Should deploys be allowed only when status == `active`?
