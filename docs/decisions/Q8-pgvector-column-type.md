# Q8 — Postgres embedding storage: native `vector` type or bytes?

**Status:** ✅ Locked 2026-05-04 — **Option A: native `vector(N)` column with pgvector.**
**Context:** [`docs/plans/M8b-M9-LongMemEval-LocalUI.md`](../plans/M8b-M9-LongMemEval-LocalUI.md) §M8b-C — PostgresStorage adapter.

---

## The question, in plain English

`SqliteStorage` stores embeddings as `BLOB` (little-endian f32 bytes — see `embedding_to_bytes` / `bytes_to_embedding` in `storage/sqlite.rs`). When we add `PostgresStorage` in M8b-C, **should we mirror that pattern (a `BYTEA` column) or use the native pgvector type?**

| Option | Column DDL | Index | Query op |
|---|---|---|---|
| **A. Native `vector(N)`** | `embedding vector(1536)` — pgvector extension required | `ivfflat (embedding vector_cosine_ops) WITH (lists = 100)` | `embedding <=> $1` (cosine distance) |
| **B. `BYTEA` (mirror SQLite)** | `embedding BYTEA` | none — full scan or app-level top-k | App-level cosine in Rust |
| **C. `float8[]` (Postgres array)** | `embedding float8[1536]` | none in stock Postgres; some via `intarray` (only int) | App-level |

---

## Why we picked Option A

### pgvector is the standard answer

Every benchmark in our comparison matrix that ships Postgres uses pgvector:

- Mem0's reference deployment uses pgvector.
- Letta's archival memory uses pgvector + Turbopuffer.
- MemOS's vec_dbs adapter list includes pgvector.
- The OMEGA, Mastra, Zep deployments all support it.

A user installing `pgvector/pgvector:pg16` for AgentGC is doing the same thing they'd do for any of these systems. We're not asking for new infra — we're using the standard infra they already know.

### Index support is the real prize

Option B (BYTEA) has no usable index. Cosine top-k against 100k rows means:
- **Option A:** ~3-5 ms with `ivfflat` (`lists=100`), most cost in the index lookup.
- **Option B:** ~200-500 ms because we read all 100k blobs, decode to `Vec<f32>`, score each, sort. Memory pressure too — the per-scope rowset balloons.

For a benchmark where M8b's job is to make AgentGC actually retrievable at production speed, Option B is a non-starter.

### Native type makes the SQL portable

`embedding <=> $1` is the cosine-distance operator. Code reads naturally:

```sql
SELECT * FROM agentgc_memories
WHERE scope = $1 AND status = 'active'
ORDER BY embedding <=> $2
LIMIT $3
```

A user who looks at our SQL recognizes the standard pgvector idiom. No custom decode/score code path. No drift between what's documented and what's running.

---

## Index choice: `ivfflat` with `lists = 100` (default)

Two pgvector index types are supported:

| Index | Build cost | Query speed | Best for |
|---|---|---|---|
| `ivfflat` | fast | fast (with right `probes`) | Up to ~1M rows. Approximate. |
| `hnsw` | slow | very fast | Larger / more demanding. Approximate. |

For AgentGC's expected per-scope size (~10k-100k rows), `ivfflat` is the right default. The `lists` parameter is the count of clusters — pgvector recommends `rows / 1000` as a starting point. We default to `lists = 100`, exposed via `PostgresStorage::open_with_index_params(...)` for callers who need to tune.

**Locked default:** `CREATE INDEX ... USING ivfflat (embedding vector_cosine_ops) WITH (lists = 100)`.

A future caller running 1M+ rows can override to `hnsw` via the open params; we don't make the choice for them in M8b.

---

## Caller's `PostgresStorage::open` shape

```rust
pub async fn open(url: &str, dimensions: usize) -> Result<Self> { /* ... */ }

pub async fn open_with_index_params(
    url: &str,
    dimensions: usize,
    params: PgVectorIndexParams,
) -> Result<Self>;

pub struct PgVectorIndexParams {
    pub kind: IndexKind,            // Ivfflat | Hnsw
    pub lists: Option<usize>,       // ivfflat
    pub m: Option<usize>,            // hnsw
    pub ef_construction: Option<usize>, // hnsw
}

impl Default for PgVectorIndexParams {
    fn default() -> Self {
        Self { kind: IndexKind::Ivfflat, lists: Some(100), m: None, ef_construction: None }
    }
}
```

---

## What about dimensions?

The `vector(N)` column type fixes `N` at table creation. AgentGC's `PostgresStorage::open(url, dimensions)` constructor takes `dimensions` because the caller knows their embedder's output size before connecting.

Mismatched dimensions later (e.g. caller switches embedder from 1536-dim OpenAI to 1024-dim BGE) is a hard error: pgvector's `INSERT` into a `vector(1536)` column with a 1024-dim value fails at write time with a constraint violation. That's the right failure mode — silent dimension mismatch is worse than a loud INSERT failure.

If a caller needs to migrate dimensions, the path is: stand up a new database with the new dimensions, re-extract content, swap connection. M8b does not ship a dimension-migration helper.

---

## Reversibility

Decision is reversible per-table, not per-row. If pgvector is rejected by a deploying org's DBA team, they can fork our migrations and substitute `BYTEA` — but they'd be giving up the index, which is the actual product. The reversibility cost is nontrivial (lose ~50× retrieval speed), so this is effectively a one-way door for users who chose Postgres for vector retrieval.

---

## What this does not decide

- The `Embedder` trait shape — that's Q9.
- Whether to add a Postgres FTS path (BM25 alternative) using `tsvector` — yes; M8b-D's BM25 implementation supplements the vector retrieval rather than replacing it. The Postgres adapter uses `to_tsvector` / `plainto_tsquery` for the BM25 component. SQLite uses an in-app BM25 over the existing FTS5 if available, else over a literal scan.
- The 0.6 cosine + 0.4 BM25 hybrid weighting — that's locked in M8b-E.
