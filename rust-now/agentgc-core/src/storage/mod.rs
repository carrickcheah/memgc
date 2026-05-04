//! Storage layer — durable persistence for `Memory` rows.
//!
//! Q4 / Q4b locked: AgentGC manages its own table inside the user's chosen
//! database (SQLite or Postgres). The trait below is the contract every
//! adapter must satisfy.
//!
//! ## Adapters
//!
//! - [`InMemoryStorage`] — process-local, for tests and quick demos.
//! - [`SqliteStorage`] — local file or in-memory SQLite (auto-migrating).
//! - `PostgresStorage` — production with auto-migrate (M2 follow-up).
//!
//! ## Same-id semantics
//!
//! `save()` is **upsert**: writing a `Memory` whose id already exists
//! replaces the existing row. Adapters needing different semantics (raise
//! on conflict, merge) must override and document.

use crate::memory::{Memory, Query};
use chrono::{DateTime, Utc};
use uuid::Uuid;

pub mod in_memory;
pub mod sqlite;
pub use in_memory::InMemoryStorage;
pub use sqlite::SqliteStorage;

#[cfg(test)]
pub(crate) mod contract;

/// Errors produced by storage backends.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// The storage backend reported an error (DB connection, serialization,
    /// migration, etc.). The inner string is for logging only — match on
    /// the variant, not the message.
    #[error("storage backend error: {0}")]
    Backend(String),
}

/// Convenience alias for `Result<T, StorageError>`.
pub type Result<T> = std::result::Result<T, StorageError>;

/// The contract every storage adapter must satisfy.
///
/// All methods are async — even in-memory adapters use `async fn` so the
/// public surface is uniform across backends. Native AFIT (Async Fn In
/// Trait, stable since Rust 1.75) means no `async-trait` macro overhead.
pub trait Storage: Send + Sync {
    /// Insert or update a memory. Same-id calls replace the existing row.
    fn save(&self, memory: Memory) -> impl Future<Output = Result<()>> + Send;

    /// Find memories matching the query. Returns up to `query.limit`
    /// results, starting at `query.offset`, sorted by importance descending
    /// then by recency (created_at descending) as the tiebreaker.
    fn query(&self, query: &Query) -> impl Future<Output = Result<Vec<Memory>>> + Send;

    /// Delete a memory by id. Mirrors SQL `DELETE WHERE id=?` semantics:
    /// deleting a non-existent id is **not** an error, it's a no-op.
    fn delete(&self, id: Uuid) -> impl Future<Output = Result<()>> + Send;

    /// Update `last_accessed` for a memory. Used by `retrieve()` (M4) to
    /// record recall frequency — the OpenClaw-style promotion signal that
    /// the future `PromotedMemory` tier (Q2 doc) will use to decide what
    /// graduates from short-term to long-term memory.
    ///
    /// Default impl is a no-op so adapters can opt in incrementally.
    /// SQL adapters should override with a targeted `UPDATE last_accessed
    /// = ? WHERE id = ?` rather than a full upsert. Touching a
    /// non-existent id is a no-op, not an error (matches SQL UPDATE
    /// semantics).
    fn touch(&self, id: Uuid, at: DateTime<Utc>) -> impl Future<Output = Result<()>> + Send {
        let _ = (id, at);
        async move { Ok(()) }
    }

    /// Save many memories. Default is sequential — adapters with bulk-write
    /// capabilities (e.g. Postgres `COPY` or multi-value `INSERT`) should
    /// override for performance.
    fn batch_save(&self, memories: Vec<Memory>) -> impl Future<Output = Result<()>> + Send {
        async move {
            for m in memories {
                self.save(m).await?;
            }
            Ok(())
        }
    }

    /// Delete many memories by id. Default is sequential.
    fn batch_delete(&self, ids: Vec<Uuid>) -> impl Future<Output = Result<()>> + Send {
        async move {
            for id in ids {
                self.delete(id).await?;
            }
            Ok(())
        }
    }
}

/// Apply the post-fetch filter, sort, and pagination contract that every
/// adapter must obey. Both `InMemoryStorage::query` and `SqliteStorage::query`
/// fetch rows by `scope` from their respective backends, then call this
/// helper to apply `tags`, `text`, sort order, and limit/offset uniformly.
///
/// Centralizing this here is what makes the contract test suite meaningful:
/// every adapter producing the same outputs for the same inputs is a
/// downstream consequence of sharing this function.
pub(crate) fn filter_sort_paginate(memories: Vec<Memory>, query: &Query) -> Vec<Memory> {
    // Hoist the lowercase needle out of the per-row loop.
    let needle = query.text.as_deref().map(str::to_lowercase);

    let mut results: Vec<Memory> = memories
        .into_iter()
        .filter(|m| query.tags.is_empty() || query.tags.iter().any(|t| m.tags.contains(t)))
        .filter(|m| match &needle {
            None => true,
            Some(n) => m.content.to_lowercase().contains(n),
        })
        .collect();

    // `total_cmp` gives a deterministic order even for NaN / infinity —
    // see `Memory::with_importance` for the construction-time clamp that
    // prevents these in normal use.
    results.sort_by(|a, b| {
        b.importance
            .total_cmp(&a.importance)
            .then(b.created_at.cmp(&a.created_at))
    });

    results
        .into_iter()
        .skip(query.offset)
        .take(query.limit)
        .collect()
}
