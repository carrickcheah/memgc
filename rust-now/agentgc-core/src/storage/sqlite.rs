//! SQLite-backed storage. Local file or in-memory database, auto-migrating.
//!
//! Q4-locked schema: see `migrations/sqlite/20260504000001_init.sql`.
//! Uses `sqlx` 0.8 with the `runtime-tokio` and `sqlite` features.

use crate::memory::{Memory, Query};
use crate::storage::{
    Result, Storage, StorageError, SweepConfig, SweepStats, filter_sort_paginate,
};
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::Row;
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use uuid::Uuid;

/// Connection pool to a SQLite database. Cheap to clone if needed (sqlx
/// pools are `Arc`-backed). Migrations run once on `open()`.
pub struct SqliteStorage {
    pool: SqlitePool,
}

impl SqliteStorage {
    /// Open or create a SQLite database at `url` and run pending migrations.
    ///
    /// Pass `"sqlite::memory:"` for an in-memory database (used by tests
    /// and ephemeral workloads).
    ///
    /// For a local file, use `"sqlite://./agentgc.db?mode=rwc"` — `rwc`
    /// means read-write-create. Without `mode=rwc`, sqlx returns an error
    /// if the file does not already exist.
    pub async fn open(url: &str) -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect(url)
            .await
            .map_err(sqlx_err)?;

        sqlx::migrate!("./migrations/sqlite")
            .run(&pool)
            .await
            .map_err(sqlx_err)?;

        Ok(Self { pool })
    }
}

impl Storage for SqliteStorage {
    async fn save(&self, memory: Memory) -> Result<()> {
        let tags_json = serde_json::to_string(&memory.tags).map_err(sqlx_err)?;
        let metadata_json = serde_json::to_string(&memory.metadata).map_err(sqlx_err)?;
        let embedding_blob = memory.embedding.as_ref().map(|v| embedding_to_bytes(v));
        let query_hashes_json = serde_json::to_string(&memory.query_hashes).map_err(sqlx_err)?;
        let recall_days_json = serde_json::to_string(&memory.recall_days).map_err(sqlx_err)?;

        sqlx::query(
            r#"
            INSERT INTO agentgc_memories (
                id, scope, content, importance, tags, created_at,
                last_accessed, ttl_seconds, embedding, metadata,
                recall_count, query_hashes, recall_days
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                scope         = excluded.scope,
                content       = excluded.content,
                importance    = excluded.importance,
                tags          = excluded.tags,
                created_at    = excluded.created_at,
                last_accessed = excluded.last_accessed,
                ttl_seconds   = excluded.ttl_seconds,
                embedding     = excluded.embedding,
                metadata      = excluded.metadata,
                recall_count  = excluded.recall_count,
                query_hashes  = excluded.query_hashes,
                recall_days   = excluded.recall_days
            "#,
        )
        .bind(memory.id.to_string())
        .bind(&memory.scope)
        .bind(&memory.content)
        .bind(memory.importance)
        .bind(&tags_json)
        .bind(memory.created_at.timestamp_millis())
        .bind(memory.last_accessed.map(|t| t.timestamp_millis()))
        .bind(memory.ttl_seconds)
        .bind(embedding_blob)
        .bind(&metadata_json)
        .bind(memory.recall_count)
        .bind(&query_hashes_json)
        .bind(&recall_days_json)
        .execute(&self.pool)
        .await
        .map_err(sqlx_err)?;

        Ok(())
    }

    async fn query(&self, query: &Query) -> Result<Vec<Memory>> {
        // Push the scope filter to SQL; let the shared helper apply
        // tag/text filters, sort order, and pagination so this adapter
        // produces byte-identical output to InMemoryStorage for the same
        // inputs (the entire point of the contract suite).
        let rows = sqlx::query(
            r#"
            SELECT id, scope, content, importance, tags, created_at,
                   last_accessed, ttl_seconds, embedding, metadata,
                   recall_count, query_hashes, recall_days
            FROM agentgc_memories
            WHERE scope = ?
            "#,
        )
        .bind(&query.scope)
        .fetch_all(&self.pool)
        .await
        .map_err(sqlx_err)?;

        let memories: Vec<Memory> = rows.iter().map(row_to_memory).collect::<Result<Vec<_>>>()?;

        Ok(filter_sort_paginate(memories, query))
    }

    async fn delete(&self, id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM agentgc_memories WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        // SQL DELETE silently affects zero rows for missing ids — matches
        // the trait contract.
        Ok(())
    }

    async fn touch(&self, id: Uuid, at: DateTime<Utc>) -> Result<()> {
        sqlx::query("UPDATE agentgc_memories SET last_accessed = ? WHERE id = ?")
            .bind(at.timestamp_millis())
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        // SQL UPDATE silently affects zero rows for missing ids — matches
        // the trait contract.
        Ok(())
    }

    async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats> {
        let now_ms = Utc::now().timestamp_millis();
        let decay_cutoff_ms = now_ms - config.decay_after.num_milliseconds();

        // All three phases share one transaction so a concurrent `save()`
        // between phases can't insert a low-importance row that phase 3
        // then collects as collateral. The in-memory adapter holds the
        // mutex across all three phases, so this closes the consistency
        // gap between adapters under concurrent writers.
        let mut tx = self.pool.begin().await.map_err(sqlx_err)?;

        // Phase 1 — decay. `COALESCE(last_accessed, created_at)` mirrors
        // the in-memory adapter's "fall back to created_at when never
        // touched" rule. `MAX(0.0, ...)` clamps the floor.
        let decayed = if config.decay_amount > 0.0 {
            sqlx::query(
                r#"
                UPDATE agentgc_memories
                SET importance = MAX(0.0, importance - ?)
                WHERE COALESCE(last_accessed, created_at) < ?
                "#,
            )
            .bind(config.decay_amount)
            .bind(decay_cutoff_ms)
            .execute(&mut *tx)
            .await
            .map_err(sqlx_err)?
            .rows_affected()
        } else {
            0
        };

        // Phase 2 — TTL expiry. ttl_seconds is stored as seconds; multiply
        // to compare against millisecond `now`.
        let expired = if config.enforce_ttl {
            sqlx::query(
                r#"
                DELETE FROM agentgc_memories
                WHERE ttl_seconds IS NOT NULL
                  AND created_at + (ttl_seconds * 1000) <= ?
                "#,
            )
            .bind(now_ms)
            .execute(&mut *tx)
            .await
            .map_err(sqlx_err)?
            .rows_affected()
        } else {
            0
        };

        // Phase 3 — collect zero / sub-threshold rows. Runs after decay
        // so a row pushed to zero in this same call gets collected here.
        let collected = sqlx::query("DELETE FROM agentgc_memories WHERE importance <= ?")
            .bind(config.gc_threshold)
            .execute(&mut *tx)
            .await
            .map_err(sqlx_err)?
            .rows_affected();

        tx.commit().await.map_err(sqlx_err)?;

        Ok(SweepStats {
            decayed,
            expired,
            collected,
        })
    }
}

fn sqlx_err<E: std::fmt::Display>(e: E) -> StorageError {
    StorageError::Backend(e.to_string())
}

fn embedding_to_bytes(e: &[f32]) -> Vec<u8> {
    e.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn bytes_to_embedding(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn row_to_memory(row: &sqlx::sqlite::SqliteRow) -> Result<Memory> {
    let id_str: String = row.try_get("id").map_err(sqlx_err)?;
    let id = Uuid::parse_str(&id_str).map_err(sqlx_err)?;

    let created_at_ms: i64 = row.try_get("created_at").map_err(sqlx_err)?;
    let created_at = DateTime::from_timestamp_millis(created_at_ms).ok_or_else(|| {
        StorageError::Backend(format!("invalid created_at timestamp: {created_at_ms}"))
    })?;

    let last_accessed_ms: Option<i64> = row.try_get("last_accessed").map_err(sqlx_err)?;
    let last_accessed = last_accessed_ms.and_then(DateTime::from_timestamp_millis);

    let tags_json: String = row.try_get("tags").map_err(sqlx_err)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).map_err(sqlx_err)?;

    let metadata_json: String = row.try_get("metadata").map_err(sqlx_err)?;
    let metadata: serde_json::Value = serde_json::from_str(&metadata_json).map_err(sqlx_err)?;

    let embedding_blob: Option<Vec<u8>> = row.try_get("embedding").map_err(sqlx_err)?;
    let embedding = embedding_blob.map(|b| bytes_to_embedding(&b));

    let query_hashes_json: String = row.try_get("query_hashes").map_err(sqlx_err)?;
    let query_hashes: Vec<String> = serde_json::from_str(&query_hashes_json).map_err(sqlx_err)?;

    let recall_days_json: String = row.try_get("recall_days").map_err(sqlx_err)?;
    let recall_days: Vec<NaiveDate> = serde_json::from_str(&recall_days_json).map_err(sqlx_err)?;

    // SQLite stores INTEGER as signed 64-bit. The Rust field is u32, so
    // clamp out-of-range values rather than crashing — a third-party
    // writer could have stuffed a negative or > u32::MAX value into the
    // column. Clamp to [0, u32::MAX] then narrow.
    let recall_count_i64: i64 = row.try_get("recall_count").map_err(sqlx_err)?;
    let recall_count = recall_count_i64.clamp(0, u32::MAX as i64) as u32;

    Ok(Memory {
        id,
        scope: row.try_get("scope").map_err(sqlx_err)?,
        content: row.try_get("content").map_err(sqlx_err)?,
        importance: row.try_get("importance").map_err(sqlx_err)?,
        tags,
        created_at,
        last_accessed,
        ttl_seconds: row.try_get("ttl_seconds").map_err(sqlx_err)?,
        embedding,
        metadata,
        recall_count,
        query_hashes,
        recall_days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::contract;

    async fn fresh() -> SqliteStorage {
        SqliteStorage::open("sqlite::memory:")
            .await
            .expect("open in-memory sqlite")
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

    /// SQLite-only: round-trip every recall-signal field with non-default
    /// values to catch the "miss one half of the upsert" risk called out
    /// in the M7a plan — the INSERT and ON CONFLICT clauses each list
    /// every column, and a typo in either half goes silently undetected
    /// without a non-default value to compare against.
    #[tokio::test]
    async fn sqlite_specific_recall_signals_round_trip() {
        use chrono::NaiveDate;

        let storage = fresh().await;
        let mut m = Memory::new("u", "with recall signals");
        m.recall_count = 7;
        m.query_hashes = vec!["abc123".into(), "deadbeef".into()];
        m.recall_days = vec![
            NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 5, 4).unwrap(),
        ];
        let id = m.id;

        // First save tests the INSERT path.
        storage.save(m.clone()).await.unwrap();

        // Second save with mutated values tests the ON CONFLICT DO UPDATE
        // path — without this, a missing column in the upsert mirror would
        // silently keep the original values.
        m.recall_count = 9;
        m.query_hashes.push("99999999".into());
        storage.save(m.clone()).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results.len(), 1, "upsert must not duplicate");
        let fetched = &results[0];
        assert_eq!(fetched.id, id);
        assert_eq!(fetched.recall_count, 9);
        assert_eq!(fetched.query_hashes.len(), 3);
        assert_eq!(fetched.query_hashes[2], "99999999");
        assert_eq!(fetched.recall_days.len(), 2);
        assert_eq!(
            fetched.recall_days[0],
            NaiveDate::from_ymd_opt(2026, 5, 1).unwrap()
        );
    }

    /// SQLite-only smoke test: round-trip the embedding `Vec<f32>` through
    /// the BLOB column without losing precision. This is the one piece of
    /// type translation that's adapter-specific and worth covering here.
    #[tokio::test]
    async fn sqlite_specific_embedding_blob_round_trips() {
        let storage = fresh().await;
        let mut m = Memory::new("u", "with embedding");
        m.embedding = Some(vec![1.0_f32, -2.5, 0.0, 0.123456, f32::EPSILON]);
        let id = m.id;
        storage.save(m.clone()).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results.len(), 1);
        let fetched = &results[0];
        assert_eq!(fetched.id, id);
        let embedding = fetched.embedding.as_ref().expect("embedding round-trips");
        assert_eq!(embedding.len(), 5);
        assert_eq!(embedding[0], 1.0);
        assert_eq!(embedding[1], -2.5);
        assert_eq!(embedding[3], 0.123456);
    }
}
