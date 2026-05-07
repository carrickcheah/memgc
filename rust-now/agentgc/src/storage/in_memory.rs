//! Process-local in-memory storage. For tests and quick demos only —
//! drops everything on process exit. Not suitable for production.

use crate::memory::{Memory, MemoryStatus, Query};
use crate::storage::{
    DrySweepRow, Result, Storage, SweepConfig, SweepStats, classify_for_sweep,
    filter_sort_paginate, is_ttl_expired,
};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

/// L2 norm of a vector. Returns `f32::sqrt(sum of squares)`.
fn norm(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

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
        //
        // M8a phase 3: status filter mirrors the SQLite adapter. Default
        // is Active-only; `include_archived` adds Archived rows. Deleted
        // is never returned (use history() for those).
        let in_scope: Vec<Memory> = self
            .map()
            .values()
            .filter(|m| m.scope == query.scope)
            .filter(|m| match m.status {
                MemoryStatus::Active => true,
                MemoryStatus::Archived => query.include_archived,
                MemoryStatus::Deleted => false,
            })
            .cloned()
            .collect();
        Ok(filter_sort_paginate(in_scope, query))
    }

    async fn search_by_embedding(
        &self,
        scope: &str,
        vector: &[f32],
        limit: usize,
    ) -> Result<Vec<(Memory, f64)>> {
        // Brute-force cosine over every active row in scope. Original
        // M8b-E design left this as the default-empty fallback; we
        // override here so the LongMemEval harness (and downstream
        // users) can run hybrid recall against InMemoryStorage without
        // needing a Postgres container. Cost is O(n) per call, fine
        // for the per-question corpora the LongMemEval harness sees
        // (~50 sessions per question).
        if vector.is_empty() {
            return Ok(Vec::new());
        }
        let q_norm = norm(vector);
        if q_norm == 0.0 {
            return Ok(Vec::new());
        }

        let candidates: Vec<Memory> = self
            .map()
            .values()
            .filter(|m| m.scope == scope)
            .filter(|m| m.status == MemoryStatus::Active)
            .filter(|m| m.embedding.is_some())
            .cloned()
            .collect();

        let mut scored: Vec<(Memory, f64)> = candidates
            .into_iter()
            .filter_map(|m| {
                let emb = m.embedding.as_ref()?;
                if emb.len() != vector.len() {
                    return None;
                }
                let n = norm(emb);
                if n == 0.0 {
                    return None;
                }
                let dot: f32 = emb.iter().zip(vector).map(|(a, b)| a * b).sum();
                let cosine = (dot / (n * q_norm)) as f64;
                Some((m, cosine.clamp(0.0, 1.0)))
            })
            .collect();

        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.truncate(limit);
        Ok(scored)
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

    async fn archive(&self, id: Uuid) -> Result<()> {
        if let Some(m) = self.map().get_mut(&id) {
            m.status = MemoryStatus::Archived;
        }
        Ok(())
    }

    async fn history(&self, lineage_id: Uuid) -> Result<Vec<Memory>> {
        let mut rows: Vec<Memory> = self
            .map()
            .values()
            .filter(|m| m.lineage_id == lineage_id)
            .cloned()
            .collect();
        rows.sort_by_key(|m| m.version);
        Ok(rows)
    }

    async fn dry_sweep(&self, config: &SweepConfig) -> Result<Vec<DrySweepRow>> {
        // Mirror sweep's "active rows only" filter so the
        // classification matches what an actual sweep would do.
        let now = Utc::now();
        let map = self.map();
        let rows: Vec<DrySweepRow> = map
            .values()
            .filter(|m| m.status == MemoryStatus::Active)
            .map(|m| {
                let (score, component_breakdown, action) = classify_for_sweep(m, config, now);
                DrySweepRow {
                    memory: m.clone(),
                    score,
                    component_breakdown,
                    action,
                }
            })
            .collect();
        Ok(rows)
    }

    async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats> {
        // Q6 ADR Option B: score in Rust, then delete. The mutex held
        // across the whole function gives the same atomicity guarantee
        // as the SqliteStorage transaction wrapper.
        //
        // M8a phase 3: sweep operates on Active rows only. Archived
        // rows are immortal until explicit delete() — that's the
        // audit guarantee.
        let now = Utc::now();
        let mut map = self.map();

        let mut scanned: u64 = 0;
        let mut expired: u64 = 0;
        let mut collected: u64 = 0;
        let to_delete: Vec<Uuid> = map
            .values()
            .filter(|m| m.status == MemoryStatus::Active)
            .filter_map(|m| {
                scanned += 1;
                if config.enforce_ttl && is_ttl_expired(m, now) {
                    expired += 1;
                    return Some(m.id);
                }
                let score = m.score(now, &config.weights, config.half_life);
                if score <= config.survival_threshold {
                    collected += 1;
                    return Some(m.id);
                }
                None
            })
            .collect();
        for id in to_delete {
            map.remove(&id);
        }

        Ok(SweepStats {
            scanned,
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
    async fn find_by_hash_returns_none_when_missing() {
        contract::find_by_hash_returns_none_when_missing(fresh().await).await;
    }
    #[tokio::test]
    async fn find_by_hash_returns_existing_row() {
        contract::find_by_hash_returns_existing_row(fresh().await).await;
    }
    #[tokio::test]
    async fn find_by_hash_is_scope_isolated() {
        contract::find_by_hash_is_scope_isolated(fresh().await).await;
    }
    #[tokio::test]
    async fn archive_excludes_row_from_default_query() {
        contract::archive_excludes_row_from_default_query(fresh().await).await;
    }
    #[tokio::test]
    async fn archive_missing_id_is_silent() {
        contract::archive_missing_id_is_silent(fresh().await).await;
    }
    #[tokio::test]
    async fn history_returns_empty_for_unknown_lineage() {
        contract::history_returns_empty_for_unknown_lineage(fresh().await).await;
    }
    #[tokio::test]
    async fn history_returns_full_chain_ordered_by_version() {
        contract::history_returns_full_chain_ordered_by_version(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_skips_archived_rows() {
        contract::sweep_skips_archived_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn find_by_hash_skips_archived_rows() {
        contract::find_by_hash_skips_archived_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_empty_storage_is_noop() {
        contract::sweep_empty_storage_is_noop(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_collects_low_scoring_stale_rows() {
        contract::sweep_collects_low_scoring_stale_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_keeps_recently_touched_rows() {
        contract::sweep_keeps_recently_touched_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_recency_uses_half_life_decay() {
        contract::sweep_recency_uses_half_life_decay(fresh().await).await;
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
    async fn sweep_score_dominates_over_legacy_importance() {
        contract::sweep_score_dominates_over_legacy_importance(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_stats_report_scanned_count() {
        contract::sweep_stats_report_scanned_count(fresh().await).await;
    }
    #[tokio::test]
    async fn sweep_zero_weights_collects_everything() {
        contract::sweep_zero_weights_collects_everything(fresh().await).await;
    }
    #[tokio::test]
    async fn search_by_text_finds_lexical_match() {
        contract::search_by_text_finds_lexical_match(fresh().await).await;
    }
    #[tokio::test]
    async fn search_by_text_ranks_rare_term_above_common() {
        contract::search_by_text_ranks_rare_term_above_common(fresh().await).await;
    }
    #[tokio::test]
    async fn search_by_text_empty_query_returns_empty() {
        contract::search_by_text_empty_query_returns_empty(fresh().await).await;
    }
    #[tokio::test]
    async fn search_by_text_respects_limit() {
        contract::search_by_text_respects_limit(fresh().await).await;
    }
    #[tokio::test]
    async fn search_by_text_is_scope_isolated() {
        contract::search_by_text_is_scope_isolated(fresh().await).await;
    }
    #[tokio::test]
    async fn search_by_embedding_default_returns_empty() {
        contract::search_by_embedding_default_returns_empty(fresh().await).await;
    }
    #[tokio::test]
    async fn dry_sweep_classifies_keep_active() {
        contract::dry_sweep_classifies_keep_active(fresh().await).await;
    }
    #[tokio::test]
    async fn dry_sweep_classifies_collect() {
        contract::dry_sweep_classifies_collect(fresh().await).await;
    }
    #[tokio::test]
    async fn dry_sweep_classifies_expire() {
        contract::dry_sweep_classifies_expire(fresh().await).await;
    }
    #[tokio::test]
    async fn dry_sweep_skips_archived_rows() {
        contract::dry_sweep_skips_archived_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn dry_sweep_matches_sweep_classification() {
        contract::dry_sweep_matches_sweep_classification(fresh().await).await;
    }
    #[tokio::test]
    async fn session_date_round_trips() {
        contract::session_date_round_trips(fresh().await).await;
    }
    #[tokio::test]
    async fn session_date_defaults_to_none_for_new_rows() {
        contract::session_date_defaults_to_none_for_new_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn session_date_range_filter_brackets_rows() {
        contract::session_date_range_filter_brackets_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn session_date_range_filter_excludes_unstamped_rows() {
        contract::session_date_range_filter_excludes_unstamped_rows(fresh().await).await;
    }
    #[tokio::test]
    async fn session_date_range_filter_inclusive_lower_exclusive_upper() {
        contract::session_date_range_filter_inclusive_lower_exclusive_upper(fresh().await).await;
    }
    #[tokio::test]
    async fn session_date_filter_unbounded_returns_all() {
        contract::session_date_filter_unbounded_returns_all(fresh().await).await;
    }
}
