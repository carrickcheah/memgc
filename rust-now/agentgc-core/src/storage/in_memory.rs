//! Process-local in-memory storage. For tests and quick demos only —
//! drops everything on process exit. Not suitable for production.

use crate::memory::{Memory, Query};
use crate::storage::{Result, Storage, filter_sort_paginate};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

/// A `HashMap<Uuid, Memory>` behind a `Mutex`. Critical sections are tiny
/// (insert / lookup / remove), so a `std::sync::Mutex` is fine even though
/// the trait is async — we never `await` while holding the lock.
#[derive(Default)]
pub struct InMemoryStorage {
    inner: Mutex<HashMap<Uuid, Memory>>,
}

impl InMemoryStorage {
    /// New empty storage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Centralized lock acquisition. Lets callers stay single-line and
    /// keeps the poison-policy in one spot if we ever swap out the mutex
    /// (e.g. to `parking_lot`).
    fn map(&self) -> MutexGuard<'_, HashMap<Uuid, Memory>> {
        self.inner.lock().expect("storage mutex poisoned")
    }
}

impl Storage for InMemoryStorage {
    async fn save(&self, memory: Memory) -> Result<()> {
        self.map().insert(memory.id, memory);
        Ok(())
    }

    async fn query(&self, query: &Query) -> Result<Vec<Memory>> {
        // Pull every row in scope, then delegate to the shared helper so
        // this adapter produces byte-identical output to SqliteStorage
        // for the same inputs (the contract suite enforces this).
        let in_scope: Vec<Memory> = self
            .map()
            .values()
            .filter(|m| m.scope == query.scope)
            .cloned()
            .collect();
        Ok(filter_sort_paginate(in_scope, query))
    }

    async fn delete(&self, id: Uuid) -> Result<()> {
        self.map().remove(&id);
        Ok(())
    }

    async fn touch(&self, id: Uuid, at: DateTime<Utc>) -> Result<()> {
        if let Some(m) = self.map().get_mut(&id) {
            m.last_accessed = Some(at);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::contract;

    async fn fresh() -> InMemoryStorage {
        InMemoryStorage::new()
    }

    #[tokio::test]
    async fn save_and_query_round_trip() {
        contract::save_and_query_round_trip(fresh().await).await;
    }
    #[tokio::test]
    async fn scope_isolation() {
        contract::scope_isolation(fresh().await).await;
    }
    #[tokio::test]
    async fn delete_removes_memory() {
        contract::delete_removes_memory(fresh().await).await;
    }
    #[tokio::test]
    async fn delete_missing_id_is_silent() {
        contract::delete_missing_id_is_silent(fresh().await).await;
    }
    #[tokio::test]
    async fn save_is_upsert() {
        contract::save_is_upsert(fresh().await).await;
    }
    #[tokio::test]
    async fn keyword_search_is_case_insensitive() {
        contract::keyword_search_is_case_insensitive(fresh().await).await;
    }
    #[tokio::test]
    async fn tag_filter_matches_any_overlap() {
        contract::tag_filter_matches_any_overlap(fresh().await).await;
    }
    #[tokio::test]
    async fn combined_text_and_tag_filter_is_and() {
        contract::combined_text_and_tag_filter_is_and(fresh().await).await;
    }
    #[tokio::test]
    async fn pagination_pages_are_disjoint() {
        contract::pagination_pages_are_disjoint(fresh().await).await;
    }
    #[tokio::test]
    async fn empty_scope_query_returns_empty() {
        contract::empty_scope_query_returns_empty(fresh().await).await;
    }
    #[tokio::test]
    async fn batch_save_persists_all() {
        contract::batch_save_persists_all(fresh().await).await;
    }
    #[tokio::test]
    async fn results_sorted_by_importance_desc() {
        contract::results_sorted_by_importance_desc(fresh().await).await;
    }
    #[tokio::test]
    async fn touch_updates_last_accessed() {
        contract::touch_updates_last_accessed(fresh().await).await;
    }
    #[tokio::test]
    async fn touch_missing_id_is_silent() {
        contract::touch_missing_id_is_silent(fresh().await).await;
    }
}
