-- AgentGC schema for SQLite. AgentGC manages this table inside the user's
-- database; it never touches anything else. Q4-locked layout.

CREATE TABLE IF NOT EXISTS agentgc_memories (
    id            TEXT    PRIMARY KEY,
    scope         TEXT    NOT NULL,
    content       TEXT    NOT NULL,
    importance    REAL    NOT NULL DEFAULT 0.5,
    tags          TEXT    NOT NULL DEFAULT '[]',     -- JSON array
    created_at    INTEGER NOT NULL,                  -- unix timestamp ms
    last_accessed INTEGER,                            -- nullable
    ttl_seconds   INTEGER,                            -- nullable
    embedding     BLOB,                               -- f32 little-endian
    metadata      TEXT    NOT NULL DEFAULT '{}'      -- JSON object
);

-- Composite indexes leading with `scope` because every retrieve query
-- starts with `WHERE scope = ?`. SQLite uses one index lookup for both
-- the WHERE and the ORDER BY when the leading column matches.

CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope
    ON agentgc_memories(scope);

CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope_created
    ON agentgc_memories(scope, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope_imp
    ON agentgc_memories(scope, importance DESC);
