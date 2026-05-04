//! Atomic facts that the agent saves and retrieves.
//!
//! `Memory` rows are persisted in the user's storage backend (SQLite or
//! Postgres). `extract()` writes them; `retrieve()` queries them. They are
//! the durable truth layer, distinct from `AgentState` (the snapshot — see
//! `schema.rs`), which is generated fresh by `consolidate()` and never
//! persisted.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// FIFO cap for `Memory::query_hashes`. Borrowed verbatim from openclaw
/// `short-term-promotion.ts:22-23` — 32 distinct query hashes is the
/// diversity-component window for the future scored sweep (M7b).
pub const MAX_QUERY_HASHES: usize = 32;

/// FIFO cap for `Memory::recall_days`. Borrowed verbatim from openclaw
/// `short-term-promotion.ts:22-23` — 16 days is the consolidation /
/// spaced-repetition window. Rolling 16-day signal is enough resolution
/// because the score saturates as the array fills.
pub const MAX_RECALL_DAYS: usize = 16;

/// One atomic memory row. Q4 / Q4b locked the field set; field types here
/// are deliberately storage-agnostic — the SQLite and Postgres adapters
/// each map them to the right native types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: Uuid,
    pub scope: String,
    pub content: String,
    pub importance: f64,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub last_accessed: Option<DateTime<Utc>>,
    pub ttl_seconds: Option<i64>,
    pub embedding: Option<Vec<f32>>,
    pub metadata: serde_json::Value,
    /// Recall-signal counter. Incremented every time `retrieve()` returns
    /// this row. Wired up in M7a phase 2; until then this stays at 0.
    /// Powers the `frequency` component of the future scored sweep (M7b).
    pub recall_count: u32,
    /// FIFO ring (cap [`MAX_QUERY_HASHES`]) of distinct query-text hashes
    /// that retrieved this row. Powers the `diversity` score component
    /// (how many *different* contexts asked for this memory).
    pub query_hashes: Vec<String>,
    /// FIFO ring (cap [`MAX_RECALL_DAYS`]) of distinct ISO dates this row
    /// was recalled on. Powers the `consolidation` (spaced-repetition)
    /// score component. Date-only granularity is intentional: multiple
    /// recalls in one day collapse to one entry.
    pub recall_days: Vec<NaiveDate>,
}

impl Memory {
    /// Build a fresh memory with sensible defaults: a new v7 UUID, current
    /// timestamp, importance 0.5, no tags, no embedding, **empty-object**
    /// metadata.
    ///
    /// `metadata` defaults to `{}` (not `null`) to match the Q4 schema
    /// default `'{}'`. M3/M4 code that calls `metadata.as_object_mut()`
    /// to attach extension fields must succeed by default.
    pub fn new(scope: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            id: Uuid::now_v7(),
            scope: scope.into(),
            content: content.into(),
            importance: 0.5,
            tags: Vec::new(),
            created_at: Utc::now(),
            last_accessed: None,
            ttl_seconds: None,
            embedding: None,
            metadata: serde_json::Value::Object(serde_json::Map::new()),
            recall_count: 0,
            query_hashes: Vec::new(),
            recall_days: Vec::new(),
        }
    }

    /// Set `importance`, clamped to `[0.0, 1.0]`. NaN falls back to the
    /// default of `0.5`.
    ///
    /// Use this in preference to direct field assignment — it guards
    /// against out-of-range or NaN LLM outputs that would otherwise
    /// scramble the storage sort order. The storage layer also defends
    /// against rogue values via `f64::total_cmp`, but this is the
    /// boundary where they should be rejected.
    pub fn with_importance(mut self, v: f64) -> Self {
        self.importance = if v.is_nan() { 0.5 } else { v.clamp(0.0, 1.0) };
        self
    }
}

/// A query against the storage backend.
///
/// `scope` is required — every memory belongs to exactly one scope and
/// queries cannot cross scope boundaries (Q2: scope is the
/// agent/user/session partition key).
///
/// **Filter semantics:** when `tags`, `text`, or `vector` are set, they
/// are **ANDed** — a memory must satisfy every non-empty filter to be
/// returned. Empty filters are ignored (a `tags: vec![]` matches all rows).
#[derive(Debug, Clone)]
pub struct Query {
    pub scope: String,
    pub limit: usize,
    pub offset: usize,
    pub tags: Vec<String>,
    /// Substring search against `content` (case-insensitive). Real backends
    /// will use FTS / pgvector; the contract is "find rows whose content
    /// matches `text`".
    pub text: Option<String>,
    /// Embedding vector for similarity search. Backends without vector
    /// support ignore this field.
    pub vector: Option<Vec<f32>>,
}

impl Query {
    /// Default query for a scope: limit 10, no filters.
    pub fn for_scope(scope: impl Into<String>) -> Self {
        Self {
            scope: scope.into(),
            limit: 10,
            offset: 0,
            tags: Vec::new(),
            text: None,
            vector: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_new_fills_defaults() {
        let m = Memory::new("user:alice", "loves blue");
        assert_eq!(m.scope, "user:alice");
        assert_eq!(m.content, "loves blue");
        assert_eq!(m.importance, 0.5);
        assert!(m.tags.is_empty());
        assert!(m.last_accessed.is_none());
        assert!(m.ttl_seconds.is_none());
        assert!(m.embedding.is_none());
    }

    #[test]
    fn memory_metadata_defaults_to_empty_object_not_null() {
        // M3/M4 code calling `m.metadata.as_object_mut()` must succeed
        // by default. The Q4 schema column is `NOT NULL DEFAULT '{}'` —
        // the Rust default must agree, otherwise the SQLite adapter will
        // serialize "null" into the column and downstream code breaks.
        let m = Memory::new("u", "x");
        assert_eq!(
            m.metadata,
            serde_json::Value::Object(serde_json::Map::new())
        );
        assert!(m.metadata.as_object().is_some());
        assert!(m.metadata.as_object().unwrap().is_empty());
    }

    #[test]
    fn memory_new_generates_unique_ids() {
        // v7 UUIDs are time-ordered but include a random component, so
        // two calls in the same nanosecond still produce distinct ids.
        let a = Memory::new("u", "x");
        let b = Memory::new("u", "x");
        assert_ne!(a.id, b.id);
    }

    #[test]
    fn with_importance_clamps_range() {
        // Below the floor.
        assert_eq!(Memory::new("u", "x").with_importance(-0.5).importance, 0.0);
        // Above the ceiling.
        assert_eq!(Memory::new("u", "x").with_importance(1.5).importance, 1.0);
        // In-range value passes through unchanged.
        assert_eq!(Memory::new("u", "x").with_importance(0.7).importance, 0.7);
    }

    #[test]
    fn with_importance_handles_nan() {
        // NaN would otherwise corrupt sort order via partial_cmp returning
        // None. Defense in depth: total_cmp in storage handles it; this is
        // the rejection at the construction boundary.
        let m = Memory::new("u", "x").with_importance(f64::NAN);
        assert!(!m.importance.is_nan());
        assert_eq!(m.importance, 0.5, "NaN falls back to default");
    }

    #[test]
    fn memory_new_initialises_recall_signals_to_empty() {
        // Phase 1 contract: new memories start with no recall history.
        // Defaulting to non-empty here would silently corrupt the future
        // scored-sweep math (a brand-new memory with `recall_count=1`
        // looks like it was already touched).
        let m = Memory::new("u", "x");
        assert_eq!(m.recall_count, 0);
        assert!(m.query_hashes.is_empty());
        assert!(m.recall_days.is_empty());
    }

    #[test]
    fn fifo_caps_match_openclaw_constants() {
        // Locks the borrowed values from openclaw
        // `short-term-promotion.ts:22-23` — diverging from upstream is a
        // decision that needs to be made deliberately, not by typo.
        assert_eq!(MAX_QUERY_HASHES, 32);
        assert_eq!(MAX_RECALL_DAYS, 16);
    }

    #[test]
    fn query_for_scope_defaults_are_sensible() {
        let q = Query::for_scope("user:alice");
        assert_eq!(q.scope, "user:alice");
        assert_eq!(q.limit, 10);
        assert_eq!(q.offset, 0);
        assert!(q.tags.is_empty());
        assert!(q.text.is_none());
        assert!(q.vector.is_none());
    }
}
