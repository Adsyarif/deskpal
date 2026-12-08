-- 003 (v1.1): audit trail for backup export/import.

CREATE TABLE backup_history (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    kind       TEXT NOT NULL CHECK (kind IN ('export', 'import')),
    file_name  TEXT NOT NULL,
    sha256     TEXT,
    status     TEXT NOT NULL CHECK (status IN ('ok', 'failed', 'rolled_back')),
    error      TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
