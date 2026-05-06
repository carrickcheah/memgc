//! Postgres-backed storage. Mirrors the SQLite adapter contract; uses
//! `pgvector` for the embedding column per the Q8 ADR.
//!
//! Schema lives in `migrations/postgres/001_init.sql` as a template — the
//! `__DIMENSIONS__` placeholder is substituted at runtime by [`open`] so
//! the `vector(N)` column type matches the caller's embedder. The
//! `pgvector/pgvector:pg16` image used in tests has the extension
//! pre-installed, so `CREATE EXTENSION IF NOT EXISTS vector` is a no-op
//! after the first connection.
//!
//! Vector binding strategy: we cast text both ways (`$N::vector` on
//! INSERT, `embedding::text` on SELECT) so we don't pull in a separate
//! pgvector Rust crate. The text format is small, exact, and matches
//! pgvector's canonical representation `[v1,v2,...]`.
//!
//! [`open`]: PostgresStorage::open

use crate::memory::{Memory, MemoryStatus, Query};
use crate::storage::{
    DrySweepRow, Result, Storage, StorageError, SweepConfig, SweepStats, classify_for_sweep,
    filter_sort_paginate, is_ttl_expired,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::de::DeserializeOwned;
use sqlx::Row;
use sqlx::postgres::{PgPool, PgPoolOptions, PgRow};
use uuid::Uuid;

/// Column list for every `SELECT` that hydrates a `Memory`. Centralized
/// so the order matches `row_to_memory` in exactly one place. The
/// embedding column is cast to text here so we can decode it without
/// the pgvector Rust crate; everything else maps to a native sqlx type.
const MEMORY_COLUMNS: &str = "id, scope, content, importance, tags, created_at, \
     last_accessed, ttl_seconds, embedding::text AS embedding_text, metadata, \
     recall_count, query_hashes, recall_days, content_hash, \
     status, version, lineage_id, session_date";

/// Init SQL template. `__DIMENSIONS__` is replaced at runtime in
/// [`PostgresStorage::open`] before execution. See the file's header
/// comment for why we don't run this through `sqlx::migrate!`.
const INIT_SQL: &str = include_str!("../../migrations/postgres/001_init.sql");

/// Connection pool to a Postgres database. Cheap to clone if needed
/// (sqlx pools are `Arc`-backed). Schema is created on `open()` if
/// missing.
pub struct PostgresStorage {
    pool: PgPool,
    /// The dimensions baked into the `embedding vector(N)` column. Kept
    /// for diagnostics and future dimension-mismatch checks; not yet
    /// validated against `Memory::embedding` at write time because the
    /// pgvector column itself rejects dimension-mismatched inserts at
    /// the database level (per Q8 ADR — that's the right failure mode).
    embedding_dimensions: usize,
}

impl PostgresStorage {
    /// Connect to a Postgres database at `url` and create the AgentGC
    /// schema if missing. `dimensions` fixes the size of the
    /// `embedding vector(N)` column at table creation time. See the Q8
    /// ADR for the dimension-migration policy (short version: stand up
    /// a fresh database if you need to switch).
    ///
    /// `url` is a libpq connection string, e.g.
    /// `postgres://user:pass@host:5432/dbname`.
    pub async fn open(url: &str, dimensions: usize) -> Result<Self> {
        if dimensions == 0 {
            return Err(StorageError::Backend(
                "PostgresStorage::open: dimensions must be > 0".into(),
            ));
        }

        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(url)
            .await
            .map_err(sqlx_err)?;

        // Substitute the runtime dimension into the template, then execute
        // it as a single multi-statement query. `simple_query` does not
        // support multiple statements via the prepared protocol, but
        // `Executor::execute` on a `&str` runs the simple-query protocol
        // which does. sqlx exposes that via `pool.execute(sql)`.
        let sql = INIT_SQL.replace("__DIMENSIONS__", &dimensions.to_string());
        sqlx::raw_sql(&sql).execute(&pool).await.map_err(sqlx_err)?;

        Ok(Self {
            pool,
            embedding_dimensions: dimensions,
        })
    }

    /// The embedding dimensions baked into this storage's table.
    pub fn dimensions(&self) -> usize {
        self.embedding_dimensions
    }
}

impl Storage for PostgresStorage {
    async fn save(&self, memory: Memory) -> Result<()> {
        let tags = serde_json::to_value(&memory.tags).map_err(sqlx_err)?;
        let query_hashes = serde_json::to_value(&memory.query_hashes).map_err(sqlx_err)?;
        let recall_days = serde_json::to_value(&memory.recall_days).map_err(sqlx_err)?;
        let embedding_text = memory.embedding.as_deref().map(embedding_to_pg_text);

        sqlx::query(
            r#"
            INSERT INTO agentgc_memories (
                id, scope, content, importance, tags, created_at,
                last_accessed, ttl_seconds, embedding, metadata,
                recall_count, query_hashes, recall_days, content_hash,
                status, version, lineage_id, session_date
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9::vector, $10,
                $11, $12, $13, $14, $15, $16, $17, $18
            )
            ON CONFLICT (id) DO UPDATE SET
                scope         = EXCLUDED.scope,
                content       = EXCLUDED.content,
                importance    = EXCLUDED.importance,
                tags          = EXCLUDED.tags,
                created_at    = EXCLUDED.created_at,
                last_accessed = EXCLUDED.last_accessed,
                ttl_seconds   = EXCLUDED.ttl_seconds,
                embedding     = EXCLUDED.embedding,
                metadata      = EXCLUDED.metadata,
                recall_count  = EXCLUDED.recall_count,
                query_hashes  = EXCLUDED.query_hashes,
                recall_days   = EXCLUDED.recall_days,
                content_hash  = EXCLUDED.content_hash,
                status        = EXCLUDED.status,
                version       = EXCLUDED.version,
                lineage_id    = EXCLUDED.lineage_id,
                session_date  = EXCLUDED.session_date
            "#,
        )
        .bind(memory.id)
        .bind(&memory.scope)
        .bind(&memory.content)
        .bind(memory.importance)
        .bind(&tags)
        .bind(memory.created_at.timestamp_millis())
        .bind(memory.last_accessed.map(|t| t.timestamp_millis()))
        .bind(memory.ttl_seconds)
        .bind(embedding_text)
        .bind(&memory.metadata)
        .bind(i64::from(memory.recall_count))
        .bind(&query_hashes)
        .bind(&recall_days)
        .bind(&memory.content_hash)
        .bind(memory.status.as_str())
        .bind(i64::from(memory.version))
        .bind(memory.lineage_id)
        .bind(memory.session_date.map(|t| t.timestamp_millis()))
        .execute(&self.pool)
        .await
        .map_err(sqlx_err)?;

        Ok(())
    }

    async fn query(&self, query: &Query) -> Result<Vec<Memory>> {
        // Same shape as the SQLite adapter: push scope + status +
        // date-range filters to SQL so the session_date partial index
        // is exercised; hand the rest to `filter_sort_paginate` so
        // both adapters produce byte-identical results for the same
        // inputs (the contract suite's whole point).
        let status_filter = if query.include_archived {
            "status IN ('active', 'archived')"
        } else {
            "status = 'active'"
        };

        let mut sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM agentgc_memories WHERE scope = $1 AND {status_filter}"
        );
        // Postgres-style positional bindings — start at $2 because $1
        // is the scope. The index passed to `format!` doubles as the
        // visual cursor for the next placeholder.
        let mut next_param: usize = 2;
        if query.session_date_after.is_some() {
            sql.push_str(&format!(
                " AND session_date IS NOT NULL AND session_date >= ${next_param}"
            ));
            next_param += 1;
        }
        if query.session_date_before.is_some() {
            sql.push_str(&format!(
                " AND session_date IS NOT NULL AND session_date < ${next_param}"
            ));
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

    async fn delete(&self, id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM agentgc_memories WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        Ok(())
    }

    async fn find_by_hash(&self, scope: &str, hash: &str) -> Result<Option<Memory>> {
        // Indexed lookup against the partial unique index
        // `idx_agentgc_memories_scope_hash`. Active-only mirrors the
        // SQLite contract: archived rows must not match dedup.
        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM agentgc_memories \
             WHERE scope = $1 AND content_hash = $2 AND content_hash <> '' AND status = 'active' \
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
        sqlx::query("UPDATE agentgc_memories SET status = 'archived' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        Ok(())
    }

    async fn history(&self, lineage_id: Uuid) -> Result<Vec<Memory>> {
        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM agentgc_memories \
             WHERE lineage_id = $1 ORDER BY version ASC"
        );
        let rows = sqlx::query(&sql)
            .bind(lineage_id)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;

        rows.iter().map(row_to_memory).collect()
    }

    async fn touch(&self, id: Uuid, at: DateTime<Utc>) -> Result<()> {
        sqlx::query("UPDATE agentgc_memories SET last_accessed = $1 WHERE id = $2")
            .bind(at.timestamp_millis())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(sqlx_err)?;
        Ok(())
    }

    async fn search_by_embedding(
        &self,
        scope: &str,
        vector: &[f32],
        limit: usize,
    ) -> Result<Vec<(Memory, f64)>> {
        // Native pgvector cosine distance via the `<=>` operator. The
        // ivfflat index from `migrations/postgres/001_init.sql` covers
        // this query with `vector_cosine_ops`.
        //
        // Distance in pgvector is `1 - cosine_similarity` (so 0 means
        // identical). We project that back to `similarity` in `[0, 1]`
        // and clamp the rare negative-cosine case (anti-aligned
        // vectors) to 0 — embedding callers expect a similarity, not a
        // signed dot product.
        if vector.is_empty() {
            return Ok(Vec::new());
        }
        let q_text = embedding_to_pg_text(vector);
        let sql = format!(
            "SELECT {MEMORY_COLUMNS}, embedding <=> $1::vector AS cosine_distance \
             FROM agentgc_memories \
             WHERE scope = $2 AND status = 'active' AND embedding IS NOT NULL \
             ORDER BY embedding <=> $1::vector \
             LIMIT $3"
        );
        let rows = sqlx::query(&sql)
            .bind(&q_text)
            .bind(scope)
            .bind(limit as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;

        rows.iter()
            .map(|row| {
                let memory = row_to_memory(row)?;
                let distance: f64 = row.try_get("cosine_distance").map_err(sqlx_err)?;
                let similarity = (1.0 - distance).clamp(0.0, 1.0);
                Ok((memory, similarity))
            })
            .collect()
    }

    async fn append_audit(&self, entry: &crate::agent::AuditEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO agentgc_audit_log \
             (op, scope_or_id, at_ms, duration_ms, ok, error_msg) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(entry.op)
        .bind(&entry.scope_or_id)
        .bind(entry.at.timestamp_millis())
        .bind(entry.duration_ms as i64)
        .bind(entry.ok)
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
        let rows = if let Some(before) = before_at_ms {
            sqlx::query(
                "SELECT op, scope_or_id, at_ms, duration_ms, ok, error_msg \
                 FROM agentgc_audit_log WHERE at_ms < $1 \
                 ORDER BY at_ms DESC, id DESC LIMIT $2",
            )
            .bind(before)
            .bind(limit as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?
        } else {
            sqlx::query(
                "SELECT op, scope_or_id, at_ms, duration_ms, ok, error_msg \
                 FROM agentgc_audit_log ORDER BY at_ms DESC, id DESC LIMIT $1",
            )
            .bind(limit as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?
        };
        rows.iter().map(audit_row_to_entry_pg).collect()
    }

    async fn dry_sweep(&self, config: &SweepConfig) -> Result<Vec<DrySweepRow>> {
        let now = Utc::now();
        let sql = format!("SELECT {MEMORY_COLUMNS} FROM agentgc_memories WHERE status = 'active'");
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
        // Q6 ADR Option B: fetch active rows in a transaction snapshot,
        // score them in Rust, batch-DELETE the collected ids inside the
        // same transaction. The same approach as SQLite — keeps the
        // sweep behavior bit-for-bit identical across adapters and
        // sidesteps the question of how to express the score formula
        // in pure SQL.
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(sqlx_err)?;

        let sql = format!("SELECT {MEMORY_COLUMNS} FROM agentgc_memories WHERE status = 'active'");
        let rows = sqlx::query(&sql)
            .fetch_all(&mut *tx)
            .await
            .map_err(sqlx_err)?;

        let memories: Vec<Memory> = rows.iter().map(row_to_memory).collect::<Result<Vec<_>>>()?;
        let scanned = memories.len() as u64;

        let mut expired: u64 = 0;
        let mut collected: u64 = 0;
        let to_delete: Vec<Uuid> = memories
            .iter()
            .filter_map(|m| {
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

        if !to_delete.is_empty() {
            // Postgres has no SQLite-style 999-parameter ceiling; bind
            // the whole list as a single `UUID[]` and let `ANY` expand
            // it. Cleaner than the chunked DELETE the SQLite adapter
            // needs.
            sqlx::query("DELETE FROM agentgc_memories WHERE id = ANY($1)")
                .bind(&to_delete)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
        }

        tx.commit().await.map_err(sqlx_err)?;

        Ok(SweepStats {
            scanned,
            expired,
            collected,
        })
    }
}

/// Decode one row from `agentgc_audit_log` (Postgres shape: `ok` is
/// native BOOLEAN, `at_ms` and `duration_ms` are BIGINT).
fn audit_row_to_entry_pg(row: &PgRow) -> Result<crate::agent::AuditEntry> {
    let op_owned: String = row.try_get("op").map_err(sqlx_err)?;
    let op_static: &'static str = match op_owned.as_str() {
        "extract" => "extract",
        "retrieve" => "retrieve",
        "retrieve_hybrid" => "retrieve_hybrid",
        "consolidate" => "consolidate",
        "sweep" => "sweep",
        "archive" => "archive",
        _ => "unknown",
    };
    let scope_or_id: String = row.try_get("scope_or_id").map_err(sqlx_err)?;
    let at_ms: i64 = row.try_get("at_ms").map_err(sqlx_err)?;
    let at = chrono::DateTime::from_timestamp_millis(at_ms)
        .ok_or_else(|| StorageError::Backend(format!("invalid at_ms: {at_ms}")))?;
    let duration_ms_i64: i64 = row.try_get("duration_ms").map_err(sqlx_err)?;
    let duration_ms = duration_ms_i64.max(0) as u64;
    let ok: bool = row.try_get("ok").map_err(sqlx_err)?;
    let error_msg: Option<String> = row.try_get("error_msg").map_err(sqlx_err)?;
    Ok(crate::agent::AuditEntry {
        op: op_static,
        scope_or_id,
        at,
        duration_ms,
        ok,
        error_msg,
    })
}

fn sqlx_err<E: std::fmt::Display>(e: E) -> StorageError {
    StorageError::Backend(e.to_string())
}

/// Encode a `Vec<f32>` as the canonical pgvector text form
/// `[v1,v2,...]`. Cast to `vector` in the INSERT statement.
fn embedding_to_pg_text(e: &[f32]) -> String {
    let mut out = String::with_capacity(e.len() * 8 + 2);
    out.push('[');
    for (i, v) in e.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        // f32::to_string is the round-trip-safe textual form.
        out.push_str(&v.to_string());
    }
    out.push(']');
    out
}

/// Parse a pgvector text form `[v1,v2,...]` into a `Vec<f32>`. Returns
/// an error on any unparseable component so we surface schema drift
/// loudly rather than silently dropping vectors.
fn parse_pg_vector(s: &str) -> Result<Vec<f32>> {
    let trimmed = s.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| {
            StorageError::Backend(format!("malformed pgvector text (no brackets): {trimmed}"))
        })?;
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|tok| {
            tok.trim().parse::<f32>().map_err(|e| {
                StorageError::Backend(format!("malformed pgvector component '{tok}': {e}"))
            })
        })
        .collect()
}

/// Decode a JSONB column into the target type. Mirrors the SQLite
/// `json_col` helper — both adapters keep `tags`, `query_hashes`,
/// `recall_days`, and `metadata` as JSON-shaped data on the wire.
fn jsonb_col<T: DeserializeOwned>(row: &PgRow, name: &str) -> Result<T> {
    let v: serde_json::Value = row.try_get(name).map_err(sqlx_err)?;
    serde_json::from_value(v).map_err(sqlx_err)
}

fn row_to_memory(row: &PgRow) -> Result<Memory> {
    let id: Uuid = row.try_get("id").map_err(sqlx_err)?;

    let created_at_ms: i64 = row.try_get("created_at").map_err(sqlx_err)?;
    let created_at = DateTime::from_timestamp_millis(created_at_ms).ok_or_else(|| {
        StorageError::Backend(format!("invalid created_at timestamp: {created_at_ms}"))
    })?;

    let last_accessed_ms: Option<i64> = row.try_get("last_accessed").map_err(sqlx_err)?;
    let last_accessed = last_accessed_ms.and_then(DateTime::from_timestamp_millis);

    // `embedding::text AS embedding_text` is in the SELECT list so we
    // can parse the canonical pgvector text form without depending on
    // the pgvector Rust crate.
    let embedding_text: Option<String> = row.try_get("embedding_text").map_err(sqlx_err)?;
    let embedding = embedding_text.map(|s| parse_pg_vector(&s)).transpose()?;

    // recall_count + version are stored as BIGINT to match SQLite's
    // 64-bit INTEGER. Clamp into u32 the same way the SQLite adapter
    // does — third-party writers can stuff out-of-range values into
    // the column, and clamping is friendlier than a hard error.
    let recall_count_i64: i64 = row.try_get("recall_count").map_err(sqlx_err)?;
    let recall_count = recall_count_i64.clamp(0, u32::MAX as i64) as u32;

    let status_str: String = row.try_get("status").map_err(sqlx_err)?;
    let status: MemoryStatus = status_str.parse().map_err(sqlx_err)?;

    // Same loud-on-corrupt-version policy as SQLite. The migration's
    // DEFAULT 1 means anything < 1 came from outside our writer, and
    // clamping it would mask the bug.
    let version_i64: i64 = row.try_get("version").map_err(sqlx_err)?;
    let version = u32::try_from(version_i64).map_err(|_| {
        StorageError::Backend(format!("memory.version out of u32 range: {version_i64}"))
    })?;
    if version < 1 {
        return Err(StorageError::Backend(format!(
            "memory.version must be >= 1, got {version}"
        )));
    }

    let lineage_id: Uuid = row.try_get("lineage_id").map_err(sqlx_err)?;

    let session_date_ms: Option<i64> = row.try_get("session_date").map_err(sqlx_err)?;
    let session_date = session_date_ms.and_then(DateTime::from_timestamp_millis);

    Ok(Memory {
        id,
        scope: row.try_get("scope").map_err(sqlx_err)?,
        content: row.try_get("content").map_err(sqlx_err)?,
        importance: row.try_get("importance").map_err(sqlx_err)?,
        tags: jsonb_col(row, "tags")?,
        created_at,
        last_accessed,
        ttl_seconds: row.try_get("ttl_seconds").map_err(sqlx_err)?,
        embedding,
        metadata: row.try_get("metadata").map_err(sqlx_err)?,
        recall_count,
        query_hashes: jsonb_col(row, "query_hashes")?,
        recall_days: jsonb_col::<Vec<NaiveDate>>(row, "recall_days")?,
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
    use crate::memory::Query;
    use crate::storage::contract;
    use testcontainers::runners::AsyncRunner;
    use testcontainers::{ContainerAsync, ImageExt};
    use testcontainers_modules::postgres::Postgres;

    /// Default embedding dimension for the contract suite. Small enough
    /// to keep test memory usage trivial; large enough to actually
    /// exercise pgvector instead of degenerating to a 1-d toy.
    const TEST_DIMENSIONS: usize = 8;

    /// Container handle paired with its storage. The container is
    /// dropped (and removed) when this guard is dropped.
    struct PgFixture {
        storage: PostgresStorage,
        // Held to keep the container alive for the duration of the test.
        // Underscore-prefix because it's intentionally unused after init.
        _container: ContainerAsync<Postgres>,
    }

    impl std::ops::Deref for PgFixture {
        type Target = PostgresStorage;
        fn deref(&self) -> &Self::Target {
            &self.storage
        }
    }

    /// Spin up a fresh `pgvector/pgvector:pg16` container per test so
    /// state never leaks. The image tag is pinned per the Q8 ADR; the
    /// pgvector extension is pre-installed so `CREATE EXTENSION` is a
    /// no-op after the first connection.
    async fn fresh() -> PgFixture {
        let container = Postgres::default()
            .with_name("pgvector/pgvector")
            .with_tag("pg16")
            .start()
            .await
            .expect("start pgvector/pgvector:pg16 container");

        let host = container.get_host().await.expect("container host");
        let port = container
            .get_host_port_ipv4(5432)
            .await
            .expect("container port");
        // testcontainers-modules/postgres defaults: user=postgres,
        // password=postgres, database=postgres.
        let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");

        let storage = PostgresStorage::open(&url, TEST_DIMENSIONS)
            .await
            .expect("open postgres storage");

        PgFixture {
            storage,
            _container: container,
        }
    }

    // The 32 contract tests below use the fresh-container-per-test
    // pattern. Containers spin up in ~300-500ms each on a warm Docker
    // daemon; the whole suite runs in well under the cargo-test
    // default timeout. Image is pinned via `with_tag("pg16")` so we
    // don't pay re-pull costs after the first run.

    #[tokio::test]
    async fn save_and_query_round_trip() {
        let s = fresh().await;
        contract::save_and_query_round_trip(s.storage).await;
    }
    #[tokio::test]
    async fn scope_isolation() {
        let s = fresh().await;
        contract::scope_isolation(s.storage).await;
    }
    #[tokio::test]
    async fn delete_removes_memory() {
        let s = fresh().await;
        contract::delete_removes_memory(s.storage).await;
    }
    #[tokio::test]
    async fn delete_missing_id_is_silent() {
        let s = fresh().await;
        contract::delete_missing_id_is_silent(s.storage).await;
    }
    #[tokio::test]
    async fn save_is_upsert() {
        let s = fresh().await;
        contract::save_is_upsert(s.storage).await;
    }
    #[tokio::test]
    async fn keyword_search_is_case_insensitive() {
        let s = fresh().await;
        contract::keyword_search_is_case_insensitive(s.storage).await;
    }
    #[tokio::test]
    async fn tag_filter_matches_any_overlap() {
        let s = fresh().await;
        contract::tag_filter_matches_any_overlap(s.storage).await;
    }
    #[tokio::test]
    async fn combined_text_and_tag_filter_is_and() {
        let s = fresh().await;
        contract::combined_text_and_tag_filter_is_and(s.storage).await;
    }
    #[tokio::test]
    async fn pagination_pages_are_disjoint() {
        let s = fresh().await;
        contract::pagination_pages_are_disjoint(s.storage).await;
    }
    #[tokio::test]
    async fn empty_scope_query_returns_empty() {
        let s = fresh().await;
        contract::empty_scope_query_returns_empty(s.storage).await;
    }
    #[tokio::test]
    async fn batch_save_persists_all() {
        let s = fresh().await;
        contract::batch_save_persists_all(s.storage).await;
    }
    #[tokio::test]
    async fn results_sorted_by_importance_desc() {
        let s = fresh().await;
        contract::results_sorted_by_importance_desc(s.storage).await;
    }
    #[tokio::test]
    async fn touch_updates_last_accessed() {
        let s = fresh().await;
        contract::touch_updates_last_accessed(s.storage).await;
    }
    #[tokio::test]
    async fn touch_missing_id_is_silent() {
        let s = fresh().await;
        contract::touch_missing_id_is_silent(s.storage).await;
    }
    #[tokio::test]
    async fn find_by_hash_returns_none_when_missing() {
        let s = fresh().await;
        contract::find_by_hash_returns_none_when_missing(s.storage).await;
    }
    #[tokio::test]
    async fn find_by_hash_returns_existing_row() {
        let s = fresh().await;
        contract::find_by_hash_returns_existing_row(s.storage).await;
    }
    #[tokio::test]
    async fn find_by_hash_is_scope_isolated() {
        let s = fresh().await;
        contract::find_by_hash_is_scope_isolated(s.storage).await;
    }
    #[tokio::test]
    async fn archive_excludes_row_from_default_query() {
        let s = fresh().await;
        contract::archive_excludes_row_from_default_query(s.storage).await;
    }
    #[tokio::test]
    async fn archive_missing_id_is_silent() {
        let s = fresh().await;
        contract::archive_missing_id_is_silent(s.storage).await;
    }
    #[tokio::test]
    async fn history_returns_empty_for_unknown_lineage() {
        let s = fresh().await;
        contract::history_returns_empty_for_unknown_lineage(s.storage).await;
    }
    #[tokio::test]
    async fn history_returns_full_chain_ordered_by_version() {
        let s = fresh().await;
        contract::history_returns_full_chain_ordered_by_version(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_skips_archived_rows() {
        let s = fresh().await;
        contract::sweep_skips_archived_rows(s.storage).await;
    }
    #[tokio::test]
    async fn find_by_hash_skips_archived_rows() {
        let s = fresh().await;
        contract::find_by_hash_skips_archived_rows(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_empty_storage_is_noop() {
        let s = fresh().await;
        contract::sweep_empty_storage_is_noop(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_collects_low_scoring_stale_rows() {
        let s = fresh().await;
        contract::sweep_collects_low_scoring_stale_rows(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_keeps_recently_touched_rows() {
        let s = fresh().await;
        contract::sweep_keeps_recently_touched_rows(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_recency_uses_half_life_decay() {
        let s = fresh().await;
        contract::sweep_recency_uses_half_life_decay(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_expires_ttl_rows() {
        let s = fresh().await;
        contract::sweep_expires_ttl_rows(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_ttl_disabled_keeps_expired() {
        let s = fresh().await;
        contract::sweep_ttl_disabled_keeps_expired(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_score_dominates_over_legacy_importance() {
        let s = fresh().await;
        contract::sweep_score_dominates_over_legacy_importance(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_stats_report_scanned_count() {
        let s = fresh().await;
        contract::sweep_stats_report_scanned_count(s.storage).await;
    }
    #[tokio::test]
    async fn sweep_zero_weights_collects_everything() {
        let s = fresh().await;
        contract::sweep_zero_weights_collects_everything(s.storage).await;
    }
    #[tokio::test]
    async fn search_by_text_finds_lexical_match() {
        let s = fresh().await;
        contract::search_by_text_finds_lexical_match(s.storage).await;
    }
    #[tokio::test]
    async fn search_by_text_ranks_rare_term_above_common() {
        let s = fresh().await;
        contract::search_by_text_ranks_rare_term_above_common(s.storage).await;
    }
    #[tokio::test]
    async fn search_by_text_empty_query_returns_empty() {
        let s = fresh().await;
        contract::search_by_text_empty_query_returns_empty(s.storage).await;
    }
    #[tokio::test]
    async fn search_by_text_respects_limit() {
        let s = fresh().await;
        contract::search_by_text_respects_limit(s.storage).await;
    }
    #[tokio::test]
    async fn search_by_text_is_scope_isolated() {
        let s = fresh().await;
        contract::search_by_text_is_scope_isolated(s.storage).await;
    }
    #[tokio::test]
    async fn dry_sweep_classifies_keep_active() {
        let s = fresh().await;
        contract::dry_sweep_classifies_keep_active(s.storage).await;
    }
    #[tokio::test]
    async fn dry_sweep_classifies_collect() {
        let s = fresh().await;
        contract::dry_sweep_classifies_collect(s.storage).await;
    }
    #[tokio::test]
    async fn dry_sweep_classifies_expire() {
        let s = fresh().await;
        contract::dry_sweep_classifies_expire(s.storage).await;
    }
    #[tokio::test]
    async fn dry_sweep_skips_archived_rows() {
        let s = fresh().await;
        contract::dry_sweep_skips_archived_rows(s.storage).await;
    }
    #[tokio::test]
    async fn dry_sweep_matches_sweep_classification() {
        let s = fresh().await;
        contract::dry_sweep_matches_sweep_classification(s.storage).await;
    }
    #[tokio::test]
    async fn session_date_round_trips() {
        let s = fresh().await;
        contract::session_date_round_trips(s.storage).await;
    }
    #[tokio::test]
    async fn session_date_defaults_to_none_for_new_rows() {
        let s = fresh().await;
        contract::session_date_defaults_to_none_for_new_rows(s.storage).await;
    }
    #[tokio::test]
    async fn session_date_range_filter_brackets_rows() {
        let s = fresh().await;
        contract::session_date_range_filter_brackets_rows(s.storage).await;
    }
    #[tokio::test]
    async fn session_date_range_filter_excludes_unstamped_rows() {
        let s = fresh().await;
        contract::session_date_range_filter_excludes_unstamped_rows(s.storage).await;
    }
    #[tokio::test]
    async fn session_date_range_filter_inclusive_lower_exclusive_upper() {
        let s = fresh().await;
        contract::session_date_range_filter_inclusive_lower_exclusive_upper(s.storage).await;
    }
    #[tokio::test]
    async fn session_date_filter_unbounded_returns_all() {
        let s = fresh().await;
        contract::session_date_filter_unbounded_returns_all(s.storage).await;
    }

    /// Postgres-specific: native pgvector cosine returns the closest
    /// embedding first. Uses crafted unit-ish vectors so the ranking is
    /// unambiguous; mirrors the smoke test from M8b-C but goes through
    /// the real `search_by_embedding` trait method.
    #[tokio::test]
    async fn postgres_specific_search_by_embedding_native_cosine() {
        let fx = fresh().await;
        let blue = vec![0.99_f32, 0.01, 0.0, 0.0, 0.0, 0.1, 0.0, 0.0];
        let azure = vec![0.95_f32, 0.05, 0.0, 0.0, 0.0, 0.3, 0.0, 0.0];
        let dog = vec![0.0_f32, 0.0, 0.99, 0.01, 0.0, 0.0, 0.1, 0.0];

        for (content, embedding) in [
            ("blue color", blue.clone()),
            ("azure shade", azure),
            ("dog animal", dog),
        ] {
            let mut m = Memory::new("u", content);
            m.embedding = Some(embedding);
            fx.storage.save(m).await.unwrap();
        }

        let results = fx.storage.search_by_embedding("u", &blue, 3).await.unwrap();
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].0.content, "blue color");
        assert_eq!(results[1].0.content, "azure shade");
        // Similarities are non-negative and the leader is highest.
        assert!(results[0].1 >= results[1].1);
        assert!(results[1].1 >= results[2].1);
        for (_, sim) in &results {
            assert!(
                (0.0..=1.0).contains(sim),
                "cosine similarity must be in [0, 1], got {sim}"
            );
        }
    }

    /// Postgres-specific: rows with no embedding are excluded from
    /// `search_by_embedding` results — pgvector cosine on NULL is
    /// undefined, so we filter at the SQL level.
    #[tokio::test]
    async fn postgres_specific_search_by_embedding_skips_null_rows() {
        let fx = fresh().await;
        let mut with_emb = Memory::new("u", "has embedding");
        with_emb.embedding = Some(vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let no_emb = Memory::new("u", "no embedding");

        fx.storage.save(with_emb).await.unwrap();
        fx.storage.save(no_emb).await.unwrap();

        let results = fx
            .storage
            .search_by_embedding("u", &[1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 10)
            .await
            .unwrap();
        assert_eq!(results.len(), 1, "only the row with an embedding qualifies");
        assert_eq!(results[0].0.content, "has embedding");
    }

    /// Postgres-specific: round-trip a `Vec<f32>` embedding through the
    /// `vector(N)` column and verify byte-exact recovery. This is the
    /// one piece of type translation that's adapter-specific (the
    /// SQLite adapter has its own version against the BLOB column).
    #[tokio::test]
    async fn postgres_specific_embedding_vector_round_trips() {
        let fx = fresh().await;
        let mut m = Memory::new("u", "with embedding");
        m.embedding = Some(vec![
            1.0_f32,
            -2.5,
            0.0,
            0.123_456,
            f32::EPSILON,
            3.5,
            -0.5,
            7.0,
        ]);
        let id = m.id;
        fx.storage.save(m.clone()).await.unwrap();

        let results = fx.storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results.len(), 1);
        let fetched = &results[0];
        assert_eq!(fetched.id, id);
        let embedding = fetched.embedding.as_ref().expect("embedding round-trips");
        assert_eq!(embedding.len(), TEST_DIMENSIONS);
        assert_eq!(embedding[0], 1.0);
        assert_eq!(embedding[1], -2.5);
        assert_eq!(embedding[3], 0.123_456);
        assert_eq!(embedding[7], 7.0);
    }

    /// Postgres-specific: writing a vector whose dimensions don't match
    /// the column's `vector(N)` typmod must fail. This is the safety
    /// net the Q8 ADR locks in — silent dimension drift is worse than
    /// a loud INSERT failure.
    #[tokio::test]
    async fn postgres_specific_dimension_mismatch_fails_at_insert() {
        let fx = fresh().await;
        let mut m = Memory::new("u", "wrong-size embedding");
        // TEST_DIMENSIONS=8; supply 4 → INSERT must fail loudly.
        m.embedding = Some(vec![1.0_f32, 2.0, 3.0, 4.0]);
        let result = fx.storage.save(m).await;
        assert!(
            result.is_err(),
            "dimension-mismatched INSERT must fail at the database level"
        );
    }

    /// Postgres-specific: every recall-signal field round-trips on
    /// both the INSERT and the ON CONFLICT DO UPDATE path. Same
    /// "miss-one-half-of-the-upsert" defense the SQLite adapter has
    /// — a typo in either branch goes undetected without a non-default
    /// value to compare against.
    #[tokio::test]
    async fn postgres_specific_recall_signals_round_trip() {
        let fx = fresh().await;
        let mut m = Memory::new("u", "with recall signals");
        m.recall_count = 7;
        m.query_hashes = vec!["abc123".into(), "deadbeef".into()];
        m.recall_days = vec![
            NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 5, 4).unwrap(),
        ];
        let id = m.id;

        fx.storage.save(m.clone()).await.unwrap();

        m.recall_count = 9;
        m.query_hashes.push("99999999".into());
        fx.storage.save(m.clone()).await.unwrap();

        let results = fx.storage.query(&Query::for_scope("u")).await.unwrap();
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

    /// Postgres-specific: pgvector cosine distance smoke test. Per the
    /// M8b-C done-when criterion, embed 4 known phrases and confirm
    /// the closest match is the expected one. Uses raw `<=>` cosine
    /// distance — M8b-E will wire this into the Storage trait properly.
    #[tokio::test]
    async fn postgres_specific_pgvector_cosine_smoke() {
        let fx = fresh().await;
        // Hand-crafted unit-length embeddings so the cosine ordering is
        // unambiguous. "blue" and "azure" share a strong dimension;
        // "dog" and "cat" share a different one. A query close to
        // "blue" should rank "blue" > "azure" > the animals.
        let blue = vec![0.99_f32, 0.01, 0.0, 0.0, 0.0, 0.1, 0.0, 0.0];
        let azure = vec![0.95_f32, 0.05, 0.0, 0.0, 0.0, 0.3, 0.0, 0.0];
        let dog = vec![0.0_f32, 0.0, 0.99, 0.01, 0.0, 0.0, 0.1, 0.0];
        let cat = vec![0.0_f32, 0.0, 0.95, 0.05, 0.0, 0.0, 0.3, 0.0];

        for (content, embedding) in [
            ("blue color", blue.clone()),
            ("azure shade", azure),
            ("dog animal", dog),
            ("cat animal", cat),
        ] {
            let mut m = Memory::new("u", content);
            m.embedding = Some(embedding);
            fx.storage.save(m).await.unwrap();
        }

        let query_text = embedding_to_pg_text(&blue);
        let rows = sqlx::query_as::<_, (String, f64)>(
            "SELECT content, embedding <=> $1::vector AS distance \
             FROM agentgc_memories \
             WHERE scope = 'u' \
             ORDER BY embedding <=> $1::vector \
             LIMIT 4",
        )
        .bind(query_text)
        .fetch_all(&fx.storage.pool)
        .await
        .expect("cosine ordered query");

        assert_eq!(rows[0].0, "blue color", "exact-match should rank first");
        assert_eq!(
            rows[1].0, "azure shade",
            "semantic neighbour should rank second"
        );
        // Distances are non-negative and monotonically non-decreasing.
        assert!(rows[0].1 <= rows[1].1);
        assert!(rows[1].1 <= rows[2].1);
    }

    #[test]
    fn embedding_pg_text_round_trips() {
        let v = vec![1.0_f32, -2.5, 0.0, 0.123_456, f32::EPSILON];
        let text = embedding_to_pg_text(&v);
        let parsed = parse_pg_vector(&text).expect("round-trip");
        assert_eq!(parsed, v);
    }

    #[test]
    fn parse_pg_vector_handles_empty_brackets() {
        assert_eq!(parse_pg_vector("[]").unwrap(), Vec::<f32>::new());
    }

    #[test]
    fn parse_pg_vector_rejects_missing_brackets() {
        assert!(parse_pg_vector("1,2,3").is_err());
    }

    #[test]
    fn parse_pg_vector_rejects_garbage_components() {
        assert!(parse_pg_vector("[1,not_a_float,3]").is_err());
    }

    #[tokio::test]
    async fn open_rejects_zero_dimensions() {
        // No container needed — argument validation happens before any
        // network round-trip.
        let result = PostgresStorage::open("postgres://localhost/", 0).await;
        assert!(matches!(result, Err(StorageError::Backend(_))));
    }
}
