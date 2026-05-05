-- M7a phase 1 — recall-signal columns for the future scored sweep (M7b).
--
-- All three are additive with safe defaults so the migration is forward-
-- compatible: existing rows look like "never recalled" without breaking
-- any reads. M7b will populate them; M7a only round-trips them.
--
-- Column choices mirror the Rust shape in `memory.rs`:
--   recall_count u32              → INTEGER NOT NULL DEFAULT 0
--   query_hashes Vec<String>      → TEXT (JSON array) NOT NULL DEFAULT '[]'
--   recall_days  Vec<NaiveDate>   → TEXT (JSON array) NOT NULL DEFAULT '[]'
--
-- SQLite's JSON1 functions (json_array_length, json_insert, json_remove)
-- are available in default builds — no extension required. This is what
-- lets phase 2 (deferred) implement FIFO caps in a single UPDATE.

ALTER TABLE agentgc_memories ADD COLUMN recall_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE agentgc_memories ADD COLUMN query_hashes TEXT    NOT NULL DEFAULT '[]';
ALTER TABLE agentgc_memories ADD COLUMN recall_days  TEXT    NOT NULL DEFAULT '[]';
