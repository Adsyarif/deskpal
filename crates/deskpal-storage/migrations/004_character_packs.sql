CREATE TABLE character_packs (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    renderer     TEXT NOT NULL,
    version      INTEGER NOT NULL,
    has_voice    INTEGER NOT NULL DEFAULT 0,
    installed_at TEXT NOT NULL
);
