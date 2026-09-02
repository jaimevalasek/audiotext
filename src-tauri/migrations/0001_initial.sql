-- AIOSON AudioText — initial local schema.
--
-- Single-user, single-machine. IDs are UUID v4 text, timestamps are RFC 3339
-- in UTC, and the original source text is always a distinct column from the
-- user's final text so an edit can never overwrite what was actually said or
-- copied.

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS ideas (
    id                TEXT PRIMARY KEY NOT NULL,
    title             TEXT NOT NULL,
    final_text        TEXT NOT NULL,
    -- Raw transcript for voice, captured clipboard snapshot for clipboard.
    source_text       TEXT,
    origin            TEXT NOT NULL CHECK (origin IN ('voice', 'clipboard', 'manual')),
    status            TEXT NOT NULL DEFAULT 'active'
                        CHECK (status IN ('active', 'archived', 'trashed')),
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    -- Relative filename inside the managed audio directory, never an absolute
    -- path: the storage root is resolved at runtime and must stay movable.
    audio_filename    TEXT,
    duration_ms       INTEGER,
    CHECK (length(title) BETWEEN 1 AND 200),
    CHECK (length(final_text) BETWEEN 1 AND 100000)
);

CREATE INDEX IF NOT EXISTS idx_ideas_status_created
    ON ideas (status, created_at DESC);

CREATE TABLE IF NOT EXISTS collections (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    color        TEXT,
    status       TEXT NOT NULL DEFAULT 'active'
                   CHECK (status IN ('active', 'archived')),
    created_at   TEXT NOT NULL,
    CHECK (length(name) BETWEEN 1 AND 80)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_collections_name
    ON collections (name COLLATE NOCASE);

CREATE TABLE IF NOT EXISTS idea_collections (
    idea_id       TEXT NOT NULL REFERENCES ideas (id) ON DELETE CASCADE,
    collection_id TEXT NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    PRIMARY KEY (idea_id, collection_id)
);

CREATE TABLE IF NOT EXISTS tags (
    id    TEXT PRIMARY KEY NOT NULL,
    name  TEXT NOT NULL,
    CHECK (length(name) BETWEEN 1 AND 40)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_tags_name
    ON tags (name COLLATE NOCASE);

CREATE TABLE IF NOT EXISTS idea_tags (
    idea_id TEXT NOT NULL REFERENCES ideas (id) ON DELETE CASCADE,
    tag_id  TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (idea_id, tag_id)
);

-- Idempotency ledger for Save / Copy & Save.
--
-- The UI generates one operation id per result card. Repeated clicks during
-- persistence resolve to the same row, so at most one idea and one clipboard
-- write happen (AC-AAT-experience-07).
CREATE TABLE IF NOT EXISTS persist_operations (
    operation_id TEXT PRIMARY KEY NOT NULL,
    idea_id      TEXT NOT NULL REFERENCES ideas (id) ON DELETE CASCADE,
    created_at   TEXT NOT NULL
);
