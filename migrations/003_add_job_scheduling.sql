PRAGMA foreign_keys = ON;

ALTER TABLE jobs ADD COLUMN next_run_at TEXT;
