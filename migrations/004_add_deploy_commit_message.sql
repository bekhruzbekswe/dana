PRAGMA foreign_keys = ON;

ALTER TABLE deploys ADD COLUMN commit_message TEXT;
