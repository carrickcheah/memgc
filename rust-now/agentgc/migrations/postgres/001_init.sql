-- AgentGC schema for Postgres. Mirrors the SQLite migrations 1+2+3+4 in a
-- single collapsed init — the Postgres adapter is new in M8b-C and has no
-- prior versions to evolve through, so the migration history starts fresh
-- here. Q4 / Q4b lock the table layout; Q8 ADR locks the pgvector column
-- type and the ivfflat default index.
--
-- This file is a TEMPLATE: `__DIMENSIONS__` is substituted at runtime by
-- `PostgresStorage::open(url, dimensions)` so the `vector(N)` column has
-- the right N for the caller's embedder. We intentionally do not feed
-- this through `sqlx::migrate!` — that macro is static and cannot accept
-- a runtime parameter, and the `vector(N)` column type is the one piece
-- of DDL that genuinely depends on the caller. Treating this file as an
-- include-and-substitute template is simpler than splitting the schema
-- across a static migration plus a runtime ALTER.

CREATE EXTENSION IF NOT EXISTS vector;

CREATE TABLE IF NOT EXISTS agentgc_memories (
    id            UUID             PRIMARY KEY,
    scope         TEXT             NOT NULL,
    content       TEXT             NOT NULL,
    importance    DOUBLE PRECISION NOT NULL DEFAULT 0.5,
    -- JSONB rather than TEXT: native indexing, server-side validation,
    -- and the same wire-form as the SQLite adapter's `serde_json::to_string`
    -- output. Both adapters therefore agree on the structural shape.
    tags          JSONB            NOT NULL DEFAULT '[]'::jsonb,
    -- BIGINT (i64 ms) mirrors the SQLite INTEGER column. We store
    -- timestamps as epoch-milliseconds rather than `TIMESTAMPTZ` so the
    -- two adapters round-trip identically — same precision, same null-
    -- semantics, no DST surprises.
    created_at    BIGINT           NOT NULL,
    last_accessed BIGINT,
    ttl_seconds   BIGINT,
    -- pgvector native type. `__DIMENSIONS__` is replaced at runtime
    -- before this file is executed; ivfflat with vector_cosine_ops
    -- requires a fixed dimension at index time.
    embedding     vector(__DIMENSIONS__),
    metadata      JSONB            NOT NULL DEFAULT '{}'::jsonb,
    -- M7a phase 1 recall-signal columns. Same defaults as SQLite.
    -- BIGINT (not INTEGER) so the column matches SQLite's 64-bit
    -- INTEGER range — `Memory::recall_count` is u32 and we don't want
    -- the Postgres adapter to silently clamp values that round-trip
    -- through SQLite without complaint.
    recall_count  BIGINT           NOT NULL DEFAULT 0,
    query_hashes  JSONB            NOT NULL DEFAULT '[]'::jsonb,
    recall_days   JSONB            NOT NULL DEFAULT '[]'::jsonb,
    -- M8a phase 1 content_hash. Default '' marks "legacy / unhashed";
    -- the partial unique index below excludes those rows from the
    -- uniqueness constraint so legacy rows don't all collide.
    content_hash  TEXT             NOT NULL DEFAULT '',
    -- M8a phase 3 lifecycle. status defaults to 'active'; lineage_id
    -- has no DEFAULT because every fresh insert must carry one (the
    -- Rust constructor sets `lineage_id = id` for new memories).
    status        TEXT             NOT NULL DEFAULT 'active',
    -- BIGINT for the same reason as recall_count above.
    version       BIGINT           NOT NULL DEFAULT 1,
    lineage_id    UUID             NOT NULL,
    -- Phase 3 — structured `session_date` for date-range filtering.
    -- Nullable BIGINT (epoch ms) mirrors SQLite. See
    -- `migrations/sqlite/20260507000002_session_date.sql` for the
    -- design rationale.
    session_date  BIGINT
);

-- Composite indexes leading with `scope` because every retrieve query
-- starts with `WHERE scope = $1`. Same set as the SQLite adapter so the
-- query-planner shape matches across backends.
CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope
    ON agentgc_memories(scope);

CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope_created
    ON agentgc_memories(scope, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope_imp
    ON agentgc_memories(scope, importance DESC);

-- M8a phase 1 partial unique index — only rows with a non-empty hash
-- participate in the constraint. Identical semantics to SQLite.
CREATE UNIQUE INDEX IF NOT EXISTS idx_agentgc_memories_scope_hash
    ON agentgc_memories(scope, content_hash)
    WHERE content_hash != '';

-- M8a phase 3 partial unique index — at most one Active row per lineage.
CREATE UNIQUE INDEX IF NOT EXISTS idx_agentgc_memories_one_active_per_lineage
    ON agentgc_memories(lineage_id)
    WHERE status = 'active';

-- M8a phase 3 lineage walk index. Used by `history(lineage_id)`.
CREATE INDEX IF NOT EXISTS idx_agentgc_memories_lineage_version
    ON agentgc_memories(lineage_id, version);

-- Phase 3 — partial index for per-scope date-range queries. Mirrors
-- the SQLite index of the same name.
CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope_session_date
    ON agentgc_memories(scope, session_date)
    WHERE session_date IS NOT NULL;

-- pgvector ivfflat index on the embedding column for cosine distance.
-- See `docs/decisions/Q8-pgvector-column-type.md` for the lists=100
-- default and the migration path to hnsw for callers running >1M rows.
CREATE INDEX IF NOT EXISTS idx_agentgc_memories_embedding_ivfflat
    ON agentgc_memories USING ivfflat (embedding vector_cosine_ops)
    WITH (lists = 100);

-- M9.1 — persistent audit log. Append-only operational log of every
-- public AgentGC handle call. Pairs with the in-memory ring buffer
-- on the handle; this table is the forensic record corporate
-- auditors and compliance reviewers ask for.
CREATE TABLE IF NOT EXISTS agentgc_audit_log (
    id           BIGSERIAL PRIMARY KEY,
    op           TEXT      NOT NULL,
    scope_or_id  TEXT      NOT NULL,
    at_ms        BIGINT    NOT NULL,
    duration_ms  BIGINT    NOT NULL,
    ok           BOOLEAN   NOT NULL,
    error_msg    TEXT
);

CREATE INDEX IF NOT EXISTS idx_agentgc_audit_log_at
    ON agentgc_audit_log(at_ms DESC);

CREATE INDEX IF NOT EXISTS idx_agentgc_audit_log_scope_op_at
    ON agentgc_audit_log(scope_or_id, op, at_ms DESC);
