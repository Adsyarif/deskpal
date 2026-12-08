-- 001: core schema. Timestamps are RFC 3339 UTC strings with millisecond precision.

CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL CHECK (json_valid(value)),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE personas (
    id                 TEXT PRIMARY KEY,
    name               TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    description        TEXT NOT NULL DEFAULT '',
    dialogue_templates TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(dialogue_templates)),
    is_custom          INTEGER NOT NULL DEFAULT 0 CHECK (is_custom IN (0, 1)),
    created_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE roles (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    description TEXT NOT NULL DEFAULT '',
    rules       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(rules)),
    is_custom   INTEGER NOT NULL DEFAULT 0 CHECK (is_custom IN (0, 1)),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE character_instances (
    id           TEXT PRIMARY KEY,
    pack_id      TEXT NOT NULL,
    display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 60),
    persona_id   TEXT NOT NULL REFERENCES personas (id) ON DELETE RESTRICT,
    monitor_id   TEXT,
    pos_x        REAL NOT NULL DEFAULT 0,
    pos_y        REAL NOT NULL DEFAULT 0,
    scale        REAL NOT NULL DEFAULT 1.0 CHECK (scale > 0 AND scale <= 4),
    volume       REAL NOT NULL DEFAULT 1.0 CHECK (volume BETWEEN 0 AND 1),
    is_visible   INTEGER NOT NULL DEFAULT 1 CHECK (is_visible IN (0, 1)),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE character_roles (
    character_id TEXT NOT NULL REFERENCES character_instances (id) ON DELETE CASCADE,
    role_id      TEXT NOT NULL REFERENCES roles (id) ON DELETE RESTRICT,
    PRIMARY KEY (character_id, role_id)
);

CREATE TABLE sticky_note_tasks (
    id           TEXT PRIMARY KEY,
    title        TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    body         TEXT NOT NULL DEFAULT '' CHECK (length(body) <= 5000),
    color        TEXT NOT NULL DEFAULT '#FFE680',
    tags         TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags)),
    start_at     TEXT,
    deadline     TEXT,
    status       TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done')),
    board_x      REAL,
    board_y      REAL,
    completed_at TEXT,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (start_at IS NULL OR deadline IS NULL OR start_at <= deadline)
);
CREATE INDEX idx_tasks_status_deadline ON sticky_note_tasks (status, deadline);

CREATE TABLE wellbeing_rules (
    id               TEXT PRIMARY KEY,
    kind             TEXT NOT NULL UNIQUE CHECK (kind IN ('drink', 'eat', 'rest', 'move')),
    enabled          INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    interval_minutes INTEGER NOT NULL CHECK (interval_minutes BETWEEN 5 AND 480),
    pause_on_idle    INTEGER NOT NULL DEFAULT 1 CHECK (pause_on_idle IN (0, 1)),
    active_from      TEXT NOT NULL DEFAULT '08:00',
    active_to        TEXT NOT NULL DEFAULT '22:00',
    updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE event_logs (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    kind       TEXT NOT NULL,
    payload    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(payload)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX idx_event_logs_created ON event_logs (created_at);
