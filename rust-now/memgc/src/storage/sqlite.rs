//! SQLite-backed storage. Local file or in-memory database, auto-migrating.
//!
//! Q4-locked schema: see `migrations/sqlite/20260504000001_init.sql`.
//! Uses `sqlx` 0.8 with the `runtime-tokio` and `sqlite` features.

use crate::memory::{Memory, MemoryStatus, Query};
use crate::storage::{
    DrySweepRow, Result, Storage, StorageError, SweepConfig, SweepStats, classify_for_sweep,
    filter_sort_paginate, is_ttl_expired,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::de::DeserializeOwned;
use sqlx::Row;
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use uuid::Uuid;

/// Column list for every `SELECT` that hydrates a `Memory`. Centralized
/// so the order matches `row_to_memory` in exactly one place.
const MEMORY_COLUMNS: &str = "id, scope, content, importance, tags, created_at, \
     last_accessed, ttl_seconds, embedding, metadata, \
     recall_count, query_hashes, recall_days, content_hash, \
     status, version, lineage_id, session_date";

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
    /// For a local file, use `"sqlite://./memgc.db?mode=rwc"` — `rwc`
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
            INSERT INTO memgc_memories (
                id, scope, content, importance, tags, created_at,
                last_accessed, ttl_seconds, embedding, metadata,
                recall_count, query_hashes, recall_days, content_hash,
                status, version, lineage_id, session_date
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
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
                recall_days   = excluded.recall_days,
                content_hash  = excluded.content_hash,
                status        = excluded.status,
                version       = excluded.version,
                lineage_id    = excluded.lineage_id,
                session_date  = excluded.session_date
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
        .bind(&memory.content_hash)
        .bind(memory.status.as_str())
        .bind(memory.version)
        .bind(memory.lineage_id.to_string())
        .bind(memory.session_date.map(|t| t.timestamp_millis()))
        .execute(&self.pool)
        .await
        .map_err(sqlx_err)?;

        Ok(())
    }

    async fn query(&self, query: &Query) -> Result<Vec<Memory>> {
        // Push the scope + status + date-range filters to SQL so the
        // session_date partial index can carry its weight; let the
        // shared helper apply tag/text filters, sort order, and
        // pagination so this adapter still produces byte-identical
        // output to InMemoryStorage for the same inputs (the entire
        // point of the contract suite).
        //
        // M8a phase 3: filter by status. Default `Active` only;
        // `include_archived = true` adds Archived rows (audit / rollback).
        // Deleted rows are never returned via query (use history() for
        // those if a caller has a legitimate need).
        let status_filter = if query.include_archived {
            "status IN ('active', 'archived')"
        } else {
            "status = 'active'"
        };

        // Phase 3 — half-open date-range clause. NULL session_date
        // rows are excluded as soon as either bound is set: the
        // partial index `idx_memgc_memories_scope_session_date`
        // already excludes NULLs, so the planner can use it directly.
        let mut sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM memgc_memories WHERE scope = ? AND {status_filter}"
        );
        if query.session_date_after.is_some() {
            sql.push_str(" AND session_date IS NOT NULL AND session_date >= ?");
        }
        if query.session_date_before.is_some() {
            sql.push_str(" AND session_date IS NOT NULL AND session_date < ?");
        }

        let mut q = sqlx::query(&sql).bind(&query.scope);
        if let Some(after) = query.session_date_after {
            q = q.bind(after.timestamp_millis());
        }
        if let Some(before) = query.session_date_before {
            q = q.bind(before.timestamp_millis());
        }

        let rows = q.fetch_all(&self.pool).await.map_err(sqlx_err)?;

        let memories: Vec<Memory> = rows.iter().map(row_to_memory).collect::<Result<Vec<_>>>()?;

        Ok(filter_sort_paginate(memories, query))
    }

    /// In-Rust cosine vector search. SQLite has no native vector index,
    /// so we load every active embedding in `scope`, score it against
    /// `vector`, and return the top-`limit`. This is O(n) per query but
    /// fine up to ~10K rows; swap in `sqlite-vec` if memgc grows past
    /// that. Memories with no embedding, with a wrong-dimension
    /// embedding, or in another scope are excluded. Returns rows paired
    /// with their cosine *similarity* in `[-1, 1]`, sorted descending.
    async fn search_by_embedding(
        &self,
        scope: &str,
        vector: &[f32],
        limit: usize,
    ) -> Result<Vec<(Memory, f64)>> {
        if vector.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let q_norm: f64 = vector
            .iter()
            .map(|x| (*x as f64) * (*x as f64))
            .sum::<f64>()
            .sqrt();
        if q_norm == 0.0 {
            return Ok(Vec::new());
        }

        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM memgc_memories \
             WHERE scope = ? AND status = 'active' AND embedding IS NOT NULL"
        );
        let rows = sqlx::query(&sql)
            .bind(scope)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;

        let mut scored: Vec<(Memory, f64)> = Vec::with_capacity(rows.len());
        for row in &rows {
            let mem = row_to_memory(row)?;
            let emb = match &mem.embedding {
                Some(e) if e.len() == vector.len() => e,
                _ => continue,
            };
            let mut dot = 0.0_f64;
            let mut m_norm = 0.0_f64;
            for (a, b) in emb.iter().zip(vector.iter()) {
                let af = *a as f64;
                let bf = *b as f64;
                dot += af * bf;
                m_norm += af * af;
            }
            let m_norm = m_norm.sqrt();
            if m_norm == 0.0 {
                continue;
            }
            let cos = dot / (m_norm * q_norm);
            scored.push((mem, cos));
        }
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);
        Ok(scored)
    }

    async fn delete(&self, id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM memgc_memories WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        // SQL DELETE silently affects zero rows for missing ids — matches
        // the trait contract.
        Ok(())
    }

    async fn find_by_hash(&self, scope: &str, hash: &str) -> Result<Option<Memory>> {
        // Indexed lookup against the M8a UNIQUE(scope, content_hash)
        // index — O(log n) instead of the trait default's O(n) scan.
        // Empty hash (legacy rows) is excluded by the partial index.
        // Active-only: dedup against archived rows would defeat the
        // archive-don't-delete guarantee (the user already moved past
        // that version of the content).
        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM memgc_memories \
             WHERE scope = ? AND content_hash = ? AND content_hash != '' AND status = 'active' \
             LIMIT 1"
        );
        let row = sqlx::query(&sql)
            .bind(scope)
            .bind(hash)
            .fetch_optional(&self.pool)
            .await
            .map_err(sqlx_err)?;

        row.as_ref().map(row_to_memory).transpose()
    }

    async fn archive(&self, id: Uuid) -> Result<()> {
        // Flip status to Archived. The partial unique index
        // `idx_memgc_memories_one_active_per_lineage` only constrains
        // status='active' rows, so flipping a row to Archived can never
        // violate the "one Active per lineage" invariant.
        sqlx::query("UPDATE memgc_memories SET status = 'archived' WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        Ok(())
    }

    async fn history(&self, lineage_id: Uuid) -> Result<Vec<Memory>> {
        // Indexed lookup against `idx_memgc_memories_lineage_version`.
        // Returns every status (active + archived + deleted) so audit
        // flows have a complete picture.
        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM memgc_memories \
             WHERE lineage_id = ? ORDER BY version ASC"
        );
        let rows = sqlx::query(&sql)
            .bind(lineage_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;

        rows.iter().map(row_to_memory).collect()
    }

    async fn touch(&self, id: Uuid, at: DateTime<Utc>) -> Result<()> {
        sqlx::query("UPDATE memgc_memories SET last_accessed = ? WHERE id = ?")
            .bind(at.timestamp_millis())
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        // SQL UPDATE silently affects zero rows for missing ids — matches
        // the trait contract.
        Ok(())
    }

    async fn append_audit(&self, entry: &crate::agent::AuditEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO memgc_audit_log \
             (op, scope_or_id, at_ms, duration_ms, ok, error_msg) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(entry.op)
        .bind(&entry.scope_or_id)
        .bind(entry.at.timestamp_millis())
        .bind(entry.duration_ms as i64)
        .bind(if entry.ok { 1_i64 } else { 0 })
        .bind(entry.error_msg.as_deref())
        .execute(&self.pool)
        .await
        .map_err(sqlx_err)?;
        Ok(())
    }

    async fn audit_log(
        &self,
        limit: usize,
        before_at_ms: Option<i64>,
    ) -> Result<Vec<crate::agent::AuditEntry>> {
        let (sql, has_cursor) = if before_at_ms.is_some() {
            (
                "SELECT op, scope_or_id, at_ms, duration_ms, ok, error_msg \
                 FROM memgc_audit_log WHERE at_ms < ? \
                 ORDER BY at_ms DESC, id DESC LIMIT ?",
                true,
            )
        } else {
            (
                "SELECT op, scope_or_id, at_ms, duration_ms, ok, error_msg \
                 FROM memgc_audit_log ORDER BY at_ms DESC, id DESC LIMIT ?",
                false,
            )
        };
        let mut q = sqlx::query(sql);
        if has_cursor {
            q = q.bind(before_at_ms.unwrap());
        }
        q = q.bind(limit as i64);
        let rows = q.fetch_all(&self.pool).await.map_err(sqlx_err)?;
        rows.iter().map(audit_row_to_entry_sqlite).collect()
    }

    async fn dry_sweep(&self, config: &SweepConfig) -> Result<Vec<DrySweepRow>> {
        // Score every active row using the same code path as `sweep`.
        // Read-only query — no transaction wrapper needed.
        let now = Utc::now();
        let sql = format!("SELECT {MEMORY_COLUMNS} FROM memgc_memories WHERE status = 'active'");
        let rows = sqlx::query(&sql)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;
        let memories: Vec<Memory> = rows.iter().map(row_to_memory).collect::<Result<Vec<_>>>()?;
        Ok(memories
            .into_iter()
            .map(|m| {
                let (score, component_breakdown, action) = classify_for_sweep(&m, config, now);
                DrySweepRow {
                    memory: m,
                    score,
                    component_breakdown,
                    action,
                }
            })
            .collect())
    }

    async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats> {
        // Q6 ADR Option B: fetch all rows in a transaction snapshot,
        // score them in Rust, batch-DELETE the collected ids inside the
        // same transaction. SQLite's missing EXP() makes the in-SQL
        // approach non-portable; this code path is identical to the
        // in-memory adapter's logic.
        //
        // sqlx's `pool.begin()` issues `BEGIN DEFERRED` on SQLite, not
        // `BEGIN IMMEDIATE`. That's fine for our purposes: the SELECT
        // acquires a SHARED lock and the chunked DELETE upgrades to
        // RESERVED. A concurrent writer hitting `SQLITE_BUSY` is
        // surfaced as an error from this call, which is the right
        // failure mode — better than silently dropping rows that
        // arrived mid-sweep.
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(sqlx_err)?;

        // M8a phase 3: sweep operates on Active rows only. Archived
        // rows are immortal until explicit delete() — that's the audit
        // guarantee.
        let sql = format!("SELECT {MEMORY_COLUMNS} FROM memgc_memories WHERE status = 'active'");
        let rows = sqlx::query(&sql)
            .fetch_all(&mut *tx)
            .await
            .map_err(sqlx_err)?;

        let memories: Vec<Memory> = rows.iter().map(row_to_memory).collect::<Result<Vec<_>>>()?;
        let scanned = memories.len() as u64;

        let mut expired: u64 = 0;
        let mut collected: u64 = 0;
        let to_delete: Vec<String> = memories
            .iter()
            .filter_map(|m| {
                if config.enforce_ttl && is_ttl_expired(m, now) {
                    expired += 1;
                    return Some(m.id.to_string());
                }
                let score = m.score(now, &config.weights, config.half_life);
                if score <= config.survival_threshold {
                    collected += 1;
                    return Some(m.id.to_string());
                }
                None
            })
            .collect();

        if !to_delete.is_empty() {
            // SQLite's parameter limit is ~999 by default; chunk to stay
            // well under it. 500 is a comfortable batch size.
            for chunk in to_delete.chunks(500) {
                let placeholders = vec!["?"; chunk.len()].join(",");
                let sql = format!("DELETE FROM memgc_memories WHERE id IN ({placeholders})");
                let mut q = sqlx::query(&sql);
                for id in chunk {
                    q = q.bind(id);
                }
                q.execute(&mut *tx).await.map_err(sqlx_err)?;
            }
        }

        tx.commit().await.map_err(sqlx_err)?;

        Ok(SweepStats {
            scanned,
            expired,
            collected,
        })
    }
}

/// Decode one row from `memgc_audit_log` (SQLite shape: `ok` is
/// `INTEGER`). The `op` field is round-tripped as `String` for
/// flexibility — even though the canonical writer uses one of the
/// hardcoded `&'static str` constants, future versions may add new
/// op names that this read path tolerates.
fn audit_row_to_entry_sqlite(row: &sqlx::sqlite::SqliteRow) -> Result<crate::agent::AuditEntry> {
    let op_owned: String = row.try_get("op").map_err(sqlx_err)?;
    let op_static: &'static str = audit_op_intern(op_owned);
    let scope_or_id: String = row.try_get("scope_or_id").map_err(sqlx_err)?;
    let at_ms: i64 = row.try_get("at_ms").map_err(sqlx_err)?;
    let at = chrono::DateTime::from_timestamp_millis(at_ms)
        .ok_or_else(|| StorageError::Backend(format!("invalid at_ms: {at_ms}")))?;
    let duration_ms_i64: i64 = row.try_get("duration_ms").map_err(sqlx_err)?;
    let duration_ms = duration_ms_i64.max(0) as u64;
    let ok_i64: i64 = row.try_get("ok").map_err(sqlx_err)?;
    let error_msg: Option<String> = row.try_get("error_msg").map_err(sqlx_err)?;
    Ok(crate::agent::AuditEntry {
        op: op_static,
        scope_or_id,
        at,
        duration_ms,
        ok: ok_i64 != 0,
        error_msg,
    })
}

/// Map an op string read from the audit log back to a `&'static str`
/// — the `AuditEntry::op` field's type. We list the canonical writers
/// here; anything unknown leaks as a `String` and we fall back to a
/// generic literal so the read API stays type-stable.
fn audit_op_intern(op: String) -> &'static str {
    match op.as_str() {
        "extract" => "extract",
        "retrieve" => "retrieve",
        "retrieve_hybrid" => "retrieve_hybrid",
        "consolidate" => "consolidate",
        "sweep" => "sweep",
        "archive" => "archive",
        _ => "unknown",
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

/// Read a TEXT column holding a JSON-encoded value and deserialize it.
/// Used for `tags`, `query_hashes`, `recall_days`, and `metadata` — every
/// column where SQLite gets a plain string but Rust wants structured data.
fn json_col<T: DeserializeOwned>(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<T> {
    let s: String = row.try_get(name).map_err(sqlx_err)?;
    serde_json::from_str(&s).map_err(sqlx_err)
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

    let embedding_blob: Option<Vec<u8>> = row.try_get("embedding").map_err(sqlx_err)?;
    let embedding = embedding_blob.map(|b| bytes_to_embedding(&b));

    // SQLite stores INTEGER as signed 64-bit. The Rust field is u32, so
    // clamp out-of-range values rather than crashing — a third-party
    // writer could have stuffed a negative or > u32::MAX value into the
    // column. Clamp to [0, u32::MAX] then narrow.
    let recall_count_i64: i64 = row.try_get("recall_count").map_err(sqlx_err)?;
    let recall_count = recall_count_i64.clamp(0, u32::MAX as i64) as u32;

    let status_str: String = row.try_get("status").map_err(sqlx_err)?;
    let status: MemoryStatus = status_str.parse().map_err(sqlx_err)?;

    // Reject corrupt versions loudly rather than clamping silently.
    // The migration sets DEFAULT=1 and Memory::new starts at 1, so any
    // value < 1 in the column is either external-writer corruption or
    // a future schema change we don't recognize. Clamping would mask
    // it; surfacing it lets the caller diagnose.
    let version_i64: i64 = row.try_get("version").map_err(sqlx_err)?;
    let version = u32::try_from(version_i64).map_err(|_| {
        StorageError::Backend(format!("memory.version out of u32 range: {version_i64}"))
    })?;
    if version < 1 {
        return Err(StorageError::Backend(format!(
            "memory.version must be >= 1, got {version}"
        )));
    }

    let lineage_id_str: String = row.try_get("lineage_id").map_err(sqlx_err)?;
    let lineage_id = Uuid::parse_str(&lineage_id_str).map_err(sqlx_err)?;

    let session_date_ms: Option<i64> = row.try_get("session_date").map_err(sqlx_err)?;
    let session_date = session_date_ms.and_then(DateTime::from_timestamp_millis);

    Ok(Memory {
        id,
        scope: row.try_get("scope").map_err(sqlx_err)?,
        content: row.try_get("content").map_err(sqlx_err)?,
        importance: row.try_get("importance").map_err(sqlx_err)?,
        tags: json_col(row, "tags")?,
        created_at,
        last_accessed,
        ttl_seconds: row.try_get("ttl_seconds").map_err(sqlx_err)?,
        embedding,
        metadata: json_col(row, "metadata")?,
        recall_count,
        query_hashes: json_col(row, "query_hashes")?,
        recall_days: json_col::<Vec<NaiveDate>>(row, "recall_days")?,
        content_hash: row.try_get("content_hash").map_err(sqlx_err)?,
        status,
        version,
        lineage_id,
        session_date,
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
