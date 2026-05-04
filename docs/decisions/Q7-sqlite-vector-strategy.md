# Q7 — SQLite vector backend: which extension, or none?

**Status:** ✅ Locked 2026-05-04 — **Option C: none. SQLite stays BM25-only.**
**Context:** [`docs/plans/M8b-M9-LongMemEval-LocalUI.md`](../plans/M8b-M9-LongMemEval-LocalUI.md) §M8b — vector retrieval lands as part of M8b.

---

## The question, in plain English

M8b adds vector retrieval to AgentGC. Postgres is the obvious answer (`pgvector` is mature, ACID, indexable). But many users will continue to use the existing `SqliteStorage` — for tests, edge deployments, or single-user dev. **Should `SqliteStorage` also support vector similarity search, and if so, via which extension?**

Three real options:

| Option | What it means | Consequences |
|---|---|---|
| **A. `sqlite-vss`** | Bundle the [asg017/sqlite-vss](https://github.com/asg017/sqlite-vss) loadable extension via `sqlx`'s `runtime-tokio` + dynamic load. | Adds a binary blob per platform (macOS / Linux / Windows × x86_64 / aarch64 = 6 prebuilt artifacts). The crate is alpha and the maintainer has stated a redesign is coming. |
| **B. `libsql`** | Replace the SQLite adapter with libsql (Turso's fork), which has native `F32_BLOB` + `vector_distance_cos`. | Locks us to a single vendor's fork. Migration story for users with existing `*.db` files is unclear. |
| **C. None** | `SqliteStorage::search_by_embedding` returns an empty `Vec`; vector retrieval requires `PostgresStorage` (M8b-C). | SQLite users get hybrid retrieval that's BM25-only. Vector path requires Postgres. |

---

## Why we picked Option C

Two reasons drive the call:

### 1. Platform packaging cost is incompatible with our M9 goal

M9 ships a Python wheel via maturin and a similar TS path later. Bundling `sqlite-vss` means:

- 6+ prebuilt binary artifacts in the wheel (one per platform × arch).
- Conditional build flags per target.
- Larger download (~10 MB delta minimum).
- A user's macOS arm64 install can produce a wheel that fails on Linux x86_64 if the extension load path drifts.

The user-facing pitch in the README is *"`uv add agentgc` works"*. Adding a fragile dynamic-load step right when we're trying to make the wheel install boringly reliable is bad sequencing.

### 2. SQLite is the test/edge backend, Postgres is the production answer

Our roadmap explicitly positions `SqliteStorage` for *local testing, edge deployment, hobby projects* and `PostgresStorage` for *production, high concurrency, vector search*. A user who needs vector retrieval at scale is using Postgres anyway. The real harm of Option C is for the dev who wants vector retrieval *during local testing* — they have to either spin up a `pgvector/pgvector:pg16` container or live with BM25 for tests.

That's an acceptable trade. Spinning up Postgres locally is a documented one-liner (`docker run -d -p 5432:5432 pgvector/pgvector:pg16`). The alternative — bundling a fragile alpha extension — costs every user (M9 install reliability) for the benefit of a few users (local vector tests).

---

## What "none" means concretely

`SqliteStorage::search_by_embedding(scope, &[f32; N], limit)` returns `Ok(Vec::new())` — no rows.

The `retrieve_hybrid` function (M8b-E) handles an empty vector result transparently: the union with BM25 results means SQLite users still get keyword retrieval; they just don't get the semantic similarity boost. The `RetrieveConfig` weighting (`0.6 * cosine + 0.4 * bm25`) silently degrades to `1.0 * bm25` because cosine scores are all zero.

This is documented in the trait method's rustdoc:

> `search_by_embedding` returns an empty `Vec` on adapters without
> native vector support (currently `SqliteStorage`). Use
> `PostgresStorage` for production vector retrieval.

---

## Reversibility

If `sqlite-vss` matures (1.0 release, stable extension load story) or libsql becomes a clear standard, Option A or B can be added later as a feature flag (`sqlx-sqlite-vss`) without changing the trait surface. The decision locks today's *default*, not the eventual ceiling.

---

## What this does not decide

- The `pgvector` index parameters (`ivfflat` vs `hnsw`, `lists` value) — that's Q8.
- The embedder trait shape — that's Q9.
- Whether AgentGC should ship a Postgres-spawning helper for local dev (e.g. `agentgc-test-postgres` xtask command) — out of scope, future polish.
