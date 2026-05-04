//! Process-local in-memory storage. For tests and quick demos only —
//! drops everything on process exit. Not suitable for production.

use crate::memory::{Memory, Query};
use crate::storage::{Result, Storage, SweepConfig, SweepStats, filter_sort_paginate};
use chrono::{DateTime, Duration, Utc};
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

    async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats> {
        let now = Utc::now();
        let decay_cutoff = now - config.decay_after;
        let mut map = self.map();

        // Phase 1 — decay stale rows. A row counts as stale when its last
        // touch (last_accessed if set, else created_at) is older than the
        // cutoff. NaN-guard via `total_cmp` mirrors the storage sort path.
        let mut decayed: u64 = 0;
        if config.decay_amount > 0.0 {
            for memory in map.values_mut() {
                let last_touch = memory.last_accessed.unwrap_or(memory.created_at);
                if last_touch < decay_cutoff {
                    memory.importance = (memory.importance - config.decay_amount).max(0.0);
                    decayed += 1;
                }
            }
        }

        // Phase 2 — TTL expiry. Skip rows without a TTL entirely.
        let mut expired: u64 = 0;
        if config.enforce_ttl {
            let to_delete: Vec<Uuid> = map
                .values()
                .filter_map(|m| {
                    let ttl_secs = m.ttl_seconds?;
                    let deadline = m.created_at + Duration::seconds(ttl_secs);
                    (now >= deadline).then_some(m.id)
                })
                .collect();
            for id in to_delete {
                map.remove(&id);
                expired += 1;
            }
        }

        // Phase 3 — collect rows at or below the threshold. Runs after
        // decay so a row pushed to zero in this sweep is collected here.
        let to_collect: Vec<Uuid> = map
            .values()
            .filter(|m| m.importance <= config.gc_threshold)
            .map(|m| m.id)
            .collect();
        let collected = to_collect.len() as u64;
        for id in to_collect {
            map.remove(&id);
        }

        Ok(SweepStats {
            decayed,
            expired,
            collected,
        })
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
    #[tokio::test]
    async fn sweep_empty_storage_is_noop() {
        contract::sweep_empty_storage_is_noop(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_decays_stale_rows() {
        contract::sweep_decays_stale_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_skips_recently_touched() {
        contract::sweep_skips_recently_touched(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_decay_clamps_at_zero() {
        contract::sweep_decay_clamps_at_zero(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_expires_ttl_rows() {
        contract::sweep_expires_ttl_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_ttl_disabled_keeps_expired() {
        contract::sweep_ttl_disabled_keeps_expired(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_collects_zero_importance() {
        contract::sweep_collects_zero_importance(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_decay_then_collect_in_one_call() {
        contract::sweep_decay_then_collect_in_one_call(fresh().await).await;
    }
}
