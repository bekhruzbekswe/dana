PRAGMA foreign_keys = OFF;

ALTER TABLE projects RENAME TO projects_old;

CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    owner_user_id TEXT NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    repo_full_name TEXT,
    repo_id INTEGER,
    branch TEXT,
    subdomain TEXT NOT NULL UNIQUE,
    hostname TEXT NOT NULL UNIQUE,
    port INTEGER NOT NULL UNIQUE,
    status TEXT NOT NULL CHECK (status IN ('pending','active','rejected','blocked')),
    installation_id INTEGER,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    approved_at TEXT,
    FOREIGN KEY (owner_user_id) REFERENCES users(id) ON DELETE CASCADE
);

INSERT INTO projects (
    id,
    owner_user_id,
    slug,
    repo_full_name,
    repo_id,
    branch,
    subdomain,
    hostname,
    port,
    status,
    installation_id,
    created_at,
    updated_at,
    approved_at
)
SELECT
    id,
    owner_user_id,
    slug,
    repo_full_name,
    repo_id,
    branch,
    subdomain,
    hostname,
    port,
    CASE
        WHEN status = 'suspended' THEN 'blocked'
        ELSE status
    END,
    installation_id,
    created_at,
    updated_at,
    approved_at
FROM projects_old;

DROP TABLE projects_old;

PRAGMA foreign_keys = ON;
