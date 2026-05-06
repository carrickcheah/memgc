-- Phase 3 — structured `session_date` column for date-range filtering.
--
-- The Rust shape (`Memory::session_date` in memory.rs) is
-- `Option<DateTime<Utc>>`; this column stores the optional in-world
-- timestamp of the event the memory describes (distinct from
-- `created_at`, which is when the row was written).
--
-- INTEGER NULL ms (matching `created_at`'s storage shape) keeps both
-- adapters in lockstep on time encoding and lets us use the same
-- `timestamp_millis()` round-trip helpers. Nullable is the backwards-
-- compat lever: existing rows had no in-world timestamp, so they keep
-- the column at NULL and are excluded from any bounded date-range
-- query (the right semantics — an unstamped row can't satisfy
-- "events in January 2023").
--
-- Index covers the dominant access pattern: per-scope range scans
-- ("what happened between t1 and t2 in scope S?"). The leading
-- `scope` column lets the planner reuse it for the WHERE clause's
-- partition predicate; the trailing `session_date` enables the
-- range half. The partial index excludes NULL rows because the
-- query never returns them once a bound is active.

ALTER TABLE agentgc_memories ADD COLUMN session_date INTEGER;

CREATE INDEX IF NOT EXISTS idx_agentgc_memories_scope_session_date
    ON agentgc_memories(scope, session_date)
    WHERE session_date IS NOT NULL;
