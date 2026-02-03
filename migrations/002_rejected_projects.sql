PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS rejected_projects (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    owner_user_id TEXT NOT NULL,
    slug TEXT NOT NULL,
    repo_full_name TEXT,
    repo_id INTEGER,
    branch TEXT,
    subdomain TEXT NOT NULL,
    hostname TEXT NOT NULL,
    port INTEGER NOT NULL,
    status TEXT NOT NULL,
    installation_id INTEGER,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    approved_at TEXT,
    rejected_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    FOREIGN KEY (owner_user_id) REFERENCES users(id) ON DELETE CASCADE
);
