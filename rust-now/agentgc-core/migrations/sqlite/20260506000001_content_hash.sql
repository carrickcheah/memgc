-- M8a phase 1 — content_hash column for verbatim-write dedup.
--
-- The Rust shape (`Memory::content_hash` in memory.rs) computes SHA-1
-- of `content` lower-case hex; this column stores that value. The
-- UNIQUE composite index on (scope, content_hash) is what makes the
-- dedup race-safe: two concurrent extract() calls with the same
-- content can't both succeed, so the second write either fails (and
-- the caller re-fetches the existing row) or upserts onto the same
-- row.
--
-- The default '' is for backward compat: existing rows had no hash;
-- they survive the migration as legacy and get hashes only when
-- they're rewritten. Documented in the M8a plan as "dedup applies to
-- new writes only; existing rows are honored as legacy."

ALTER TABLE agentgc_memories ADD COLUMN content_hash TEXT NOT NULL DEFAULT '';

-- Partial unique index — only rows with a non-empty hash are subject
-- to the constraint, so legacy rows (DEFAULT '') don't all collide.
CREATE UNIQUE INDEX IF NOT EXISTS idx_agentgc_memories_scope_hash
    ON agentgc_memories(scope, content_hash)
    WHERE content_hash != '';
