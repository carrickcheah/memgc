-- M8a phase 3 — auditable memory: status state machine + version chain.
--
-- Three additive columns plus a partial unique index that enforces the
-- invariant "at most one Active row per lineage." The Rust shape lives
-- in memory.rs (`MemoryStatus` enum + `version: u32` + `lineage_id: Uuid`).
--
-- Backfill semantics: existing rows had no lineage tracking, so each
-- one becomes its own lineage of length 1 (lineage_id = id, version = 1,
-- status = 'active'). This is the correct interpretation: "before M8a,
-- every save was a fresh chain." Future updates to those rows will
-- extend their lineages normally.

ALTER TABLE agentgc_memories ADD COLUMN status     TEXT    NOT NULL DEFAULT 'active';
ALTER TABLE agentgc_memories ADD COLUMN version    INTEGER NOT NULL DEFAULT 1;
ALTER TABLE agentgc_memories ADD COLUMN lineage_id TEXT    NOT NULL DEFAULT '';

-- Backfill lineage_id = id for every existing row. The DEFAULT '' above
-- is a placeholder so the ALTER TABLE works on tables with existing
-- rows; this UPDATE replaces it with the actual id.
UPDATE agentgc_memories SET lineage_id = id WHERE lineage_id = '';

-- Partial unique index: only Active rows are subject to the
-- one-per-lineage rule. Archived / Deleted rows can coexist freely
-- under the same lineage_id, which is exactly what we need for
-- history(lineage_id) to return the full chain.
CREATE UNIQUE INDEX IF NOT EXISTS idx_agentgc_memories_one_active_per_lineage
    ON agentgc_memories(lineage_id)
    WHERE status = 'active';

-- Composite index for history() lookups by lineage.
CREATE INDEX IF NOT EXISTS idx_agentgc_memories_lineage_version
    ON agentgc_memories(lineage_id, version);
