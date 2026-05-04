//! Atomic facts that the agent saves and retrieves.
//!
//! `Memory` rows are persisted in the user's storage backend (SQLite or
//! Postgres). `extract()` writes them; `retrieve()` queries them. They are
//! the durable truth layer, distinct from `AgentState` (the snapshot — see
//! `schema.rs`), which is generated fresh by `consolidate()` and never
//! persisted.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
}

impl Memory {
    /// Build a fresh memory with sensible defaults: a new v7 UUID, current
    /// timestamp, importance 0.5, no tags, no embedding, null metadata.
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
            metadata: serde_json::Value::Null,
        }
    }
}

/// A query against the storage backend.
///
/// `scope` is required — every memory belongs to exactly one scope and
/// queries cannot cross scope boundaries (Q2: scope is the agent/user/session
/// partition key). All other fields are optional filters.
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
        assert_eq!(m.metadata, serde_json::Value::Null);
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
