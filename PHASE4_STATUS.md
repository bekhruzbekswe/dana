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

## Phase 4 completion checklist

Completed:
- Provision + deploy pipeline on approval.
- Nginx + systemd provisioning.
- Releases + retention + health check.

Remaining to fully close Phase 4:
- Implement full status transitions with correct system effects.
- Clean delete and soft delete semantics defined and implemented.
- Confirm `systemd` and `nginx` behavior on Pi without the Docker shim.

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

## Next development direction

Priority 1: Status transition handlers
- Implement lifecycle actions for `blocked`, `rejected`, `pending` transitions.
- Add helper functions for stop/remove systemd units and nginx configs.
- Add soft-delete fields to `projects` (e.g., `deleted_at`, `deleted_by_status`) or reuse `status` + timestamps.

Priority 2: Webhook auto-deploy (Phase 5)
- Implement GitHub webhook verification and enqueue deploy jobs.
- Enforce branch match and project status (only `active`).

Priority 3: Project detail view (dana-web)
- Add UI for project detail: deploy history, logs, status, and recent releases.
- Add API endpoints for logs + status and wire them in UI.

Priority 4: Operator UX and observability
- Improve error details for build, git, systemd, nginx actions.
- Add structured logging for each deploy step with durations.

## Suggested Pi hardening adjustments (post-Docker)
- Disable default nginx site and ensure `/etc/nginx/conf.d/*.conf` includes project configs directly.
- Verify `systemd` unit hardening and resource limits on Pi.
- Replace Docker shim with real `systemctl` and `journalctl`.
