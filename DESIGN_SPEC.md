# DESIGN_SPEC.md — Dana (JS-first) v1

## 0. Goal
Dana is a single-node, Raspberry Pi mini-PaaS:
- Users sign up → connect GitHub → request deploy (repo+branch+subdomain) → admin approves/rejects → app goes live at `https://<sub>.<base_domain>`.
- Auto-deploy on push to configured branch for all approved projects.
- Runtime v1: Node.js services (JS/TS) supervised by systemd, routed by Nginx behind Cloudflare Tunnel.
- Isolation: “golden middle” via per-project Linux user + systemd sandboxing + resource limits.

Non-goals (v1):
- Containers, multi-host, custom domains, multi-runtime buildpacks, per-project Node versions (keep in mind only).

## 1. Components (separate repos)
- **danad** (Rust daemon, hosted on the Pi)
  - HTTP API (auth, projects, admin actions, logs/status)
  - GitHub App integration (repo access + webhooks)
  - Job queue/runner (deploy pipeline)
  - Renders/applies Nginx + systemd configs
  - SQLite state store

- **dana-web** (separate repo, hosted externally e.g. Vercel)
  - Vite + React + TypeScript
  - shadcn/ui default theme + TailwindCSS
  - Talks to danad via HTTPS API
  - Stateless; no SSR required

## 2. DNS / hostnames
Base domain: `BASE_DOMAIN` (e.g., `example.com`).

Reserved system hostnames:
- `api.BASE_DOMAIN` → danad API (Cloudflare Tunnel → Nginx → danad)
- `app.BASE_DOMAIN` (optional) → dana-web (Vercel)

User projects:
- `<sub>.BASE_DOMAIN` → project apps (Cloudflare Tunnel → Nginx → systemd service)

Subdomain uniqueness enforced platform-side.

## 3. Hosting model (frontend separate)
- dana-web hosted on Vercel; calls `https://api.BASE_DOMAIN`.
- danad enables CORS for allowed origins (`https://app.BASE_DOMAIN` + local dev).
- Auth:
  - Prefer token-based auth (Bearer) for simplest cross-origin setup.
  - If cookie sessions are used, configure `SameSite=None; Secure` and domain carefully.

## 4. Paths (Pi)
Configurable base path default: `/srv/dana`.
- Projects root: `/srv/dana/projects`

Generated configs:
- Nginx per-project: `/etc/nginx/conf.d/dana/<slug>.conf`
- systemd units: `/etc/systemd/system/dana-<slug>.service`

## 5. Routing (Pi)
- Cloudflare Tunnel forwards `*.BASE_DOMAIN` to Nginx on the Pi.
- Nginx routes by hostname:
  - `api.BASE_DOMAIN` → danad (localhost port, e.g., 8080)
  - `<sub>.BASE_DOMAIN` → `http://127.0.0.1:<port>`

TLS terminates at Cloudflare (recommended). Nginx can listen on HTTP locally.

## 6. Project runtime contract (Node.js)
Repo must include `package.json`.
- Required: `scripts.start`
- Optional: `scripts.build`

Build (as `dana_<slug>`):
- `npm ci`
- if `scripts.build` exists: `npm run build`

Run:
- `PORT=<allocated>`
- `npm start`

Healthcheck (v1 minimal):
- TCP connect OR optional HTTP GET path.

## 7. Project layout (Pi)
`/srv/dana/projects/<slug>/`
- `repo/`
- `releases/<id>/app/`
- `shared/`
- `current` -> `releases/<id>`
- `meta/env`

Retention: keep last N releases (default 5).

## 8. Reservation model (subdomain + port)
On project request:
- validate subdomain
- insert project with `status=pending` (reserves subdomain)
- allocate+persist port (reserves port)

On reject:
- delete project + related rows, freeing reservations

Pending TTL (recommended): auto-expire pending requests after configurable duration.

## 9. Port allocation
Range default: `20000–40000`.
- iterate → skip DB-assigned → bind test → persist.

## 10. Isolation & limits
Per project:
- Linux user `dana_<slug>`
- builds/app run as that user

systemd hardening baseline + resource defaults:
- CPUQuota, MemoryMax, TasksMax, restart policy, strict FS protections (see previous version).

## 11. GitHub Integration (GitHub App)
- Users login with GitHub OAuth (identity).
- Users install Dana GitHub App and select repos.
- Webhooks + short-lived installation tokens used for `git fetch`.
- Verify webhook signatures.

## 12. Approval workflow
- User creates request (pending).
- Admin sets status via single endpoint:
  - approve → active + provision + first deploy
  - reject → delete request

## 13. Deploy pipeline
Queued → syncing → building → releasing → restarting → verifying → succeeded/failed/rolled_back.
Rollback switches `current` symlink to previous release.

## 14. Nginx management
Transactional writes: temp → `nginx -t` → atomic move → reload.

## 15. systemd management
Write unit → atomic move → `systemctl daemon-reload` → restart.

## 16. API surface (danad at api.BASE_DOMAIN)
User:
- `GET  /v1/me`
- `POST /v1/projects`
- `GET  /v1/projects`
- `GET  /v1/projects/:id`
- `GET  /v1/projects/:id/logs?lines=200`

Admin:
- `GET   /v1/admin/projects?status=pending`
- `PATCH /v1/admin/projects/:id` `{ "status": "active" | "rejected" }`
- `POST  /v1/admin/projects/:id/deploy`
- `POST  /v1/admin/projects/:id/rollback` `{ "release_id": "..." }`

Webhook:
- `POST /v1/webhooks/github`

## 17. SQLite schema (minimum)
Same as prior version; include `installation_id` on projects.

## 18. danad config (TOML)
- base_domain
- base paths
- nginx/systemd paths
- danad bind addr/port
- github app: app_id, private_key_path, webhook_secret
- github oauth: client id/secret + callback url
- default limits, retention, pending TTL
- CORS allowed origins