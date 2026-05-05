-- M9.1 — persistent audit log table.
--
-- Append-only operational log of every public AgentGC handle call.
-- Pairs with the in-memory ring buffer that already lives on the
-- handle: the in-memory log is for live UI tailing, this table is
-- the forensic record auditors and compliance reviewers ask for.
--
-- Each row records: which op fired, on which scope/id, when, how
-- long it took, whether it succeeded, and (when it didn't) the
-- error class. We deliberately do NOT store the request payload or
-- the LLM response — those would balloon the log and reintroduce
-- the data-residency question this layer is meant to keep clean.

CREATE TABLE IF NOT EXISTS agentgc_audit_log (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    op           TEXT    NOT NULL,        -- "extract" / "retrieve" / "consolidate" / "sweep" / "archive" / etc.
    scope_or_id  TEXT    NOT NULL,        -- target scope name or memory/lineage id
    at_ms        INTEGER NOT NULL,        -- unix epoch ms (matches the rest of the schema)
    duration_ms  INTEGER NOT NULL,        -- wall-clock latency
    ok           INTEGER NOT NULL,        -- 0 / 1; SQLite has no native bool
    error_msg    TEXT                     -- nullable; populated only when ok = 0
);

-- Time-range queries are the dominant access pattern: "show me the
-- last 100 ops", "what happened between 9am and 10am". Index on
-- at_ms covers both.
CREATE INDEX IF NOT EXISTS idx_agentgc_audit_log_at
    ON agentgc_audit_log(at_ms DESC);

-- "Show me every retrieve on scope alice yesterday" — covered by a
-- scope+op+time composite. Optional; rebuild later if it dominates.
CREATE INDEX IF NOT EXISTS idx_agentgc_audit_log_scope_op_at
    ON agentgc_audit_log(scope_or_id, op, at_ms DESC);
