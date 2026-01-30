# AGENT.md — Build Dana (danad repo) with GPT Codex (OpenCode)

## Repo scope
This repository contains **only danad** (Rust backend running on the Pi).
The frontend (**dana-web**) is a separate repository deployed to Vercel.

## Goal
Implement danad v1 per DESIGN_SPEC.md:
- API at `api.BASE_DOMAIN`
- GitHub App integration (repo access + webhooks)
- Project request → admin approve/reject → deploy
- Auto-deploy on push
- systemd + nginx provisioning
- SQLite state store

## Repo layout (keep simple at repo root)
- `src/`
- `templates/` (nginx + systemd)
- `migrations/` (SQLite)
- `config/danad.toml.example`
- `DESIGN_SPEC.md`
- `AGENT.md`
- `README.md`

## Tech choices
- Rust 2021
- HTTP: `axum` + `tower`
- Async: `tokio`
- DB: `sqlx` (sqlite) + migrations
- Templates: `tera`
- GitHub App:
    - create JWT (app private key)
    - exchange installation id → access token
    - verify webhook signature (HMAC)
- Shell-outs: `tokio::process::Command`

## Phases (strict order)
### Phase 1 — Core
1) Config loader + validation.
2) SQLite schema + migrations.
3) Models/enums + validators (subdomain, repo identifiers).
4) Auth: GitHub OAuth login (identity). Admin flag set manually in DB for v1.

### Phase 2 — Requests + reservations
1) `POST /v1/projects`:
    - validate subdomain
    - insert `projects` row `status=pending`
    - allocate+persist port
2) Admin:
    - list pending
    - `PATCH /v1/admin/projects/:id` set `active` or `rejected`
    - if rejected: delete project + related rows + cleanup filesystem artifacts

### Phase 3 — GitHub App linking
- Store `installation_id` on the project.
- Provide endpoint(s) to complete installation linking from the web client flow.

### Phase 4 — Provisioning + deploy
On approve:
1) create linux user `dana_<slug>` (idempotent)
2) create dirs under `/srv/dana/projects/<slug>`
3) write env file
4) render/write systemd unit + `systemctl daemon-reload`
5) render/write nginx conf + `nginx -t` + reload
6) enqueue first deploy

Deploy runner:
- project lock
- git fetch/checkout using GitHub App token
- run `npm ci` + optional `npm run build` as `dana_<slug>`
- create release + atomic `current` switch
- restart service
- verify readiness
- rollback on failure
- enforce retention

### Phase 5 — Webhook auto-deploy
- `POST /v1/webhooks/github`:
    - verify signature
    - match repo+branch to active project
    - enqueue deploy job with commit sha + installation id

### Phase 6 — Logs/status + CORS
- Logs via `journalctl -u dana-<slug>`
- Status via `systemctl is-active`
- CORS allow `app.BASE_DOMAIN` + dev origins

## Hard requirements
- Never run build/app as root.
- Reserve subdomain+port at request time.
- Transactional nginx writes (`nginx -t` before reload).
- Idempotent approve.
- Clean deletion on reject.
- Webhook verification mandatory.
