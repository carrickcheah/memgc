# M8b → M9 → LongMemEval → Local UI

A single phased plan for the four pending roadmap items, sequenced and detailed.

Status: **All four planned, none started**
Authored: 2026-05-04
Source signal: Mem0 / MemOS / Letta / mempalace borrow list (M8b), uniffi maturin tooling (M9), mempalace `lme_split_50_450.json` (benchmark), Bun + Hono + React stack per global CLAUDE.md (UI).

---

## TL;DR

Four milestones, one bundled plan. Sequenced by dependency:

```
M8b  ─┬─ unlocks LongMemEval (vector retrieval is a prerequisite for hitting 80% R@5)
      └─ unlocks higher comparison-matrix numbers

LongMemEval  ─── runs immediately after M8b green; publishable benchmark number

M9   ─── Python wheel; doesn't depend on M8b or LongMemEval, but
         ships better when the headline retrieval story is in

Local UI  ─── last; needs M8b's per-component score data + new
              dry_sweep + audit log primitives
```

**Total estimated effort:** ~13-17 focused days end-to-end.

| Milestone | Effort | What it unlocks |
|---|---|---|
| M8b — Vector retrieval + hybrid recall | 5-7 days | Production retrieval; benchmarkable on LongMemEval |
| LongMemEval benchmark run | 2 days | Public R@5 number on the field-standard benchmark |
| M9 — Python wheel via maturin | 3-4 days | `uv add agentgc` works from a fresh venv |
| Local Web UI (read-only) | 3-4 days | Dev-tool: visualize memory state, score breakdown, lineage chains |

**Per-phase workflow** (every phase, every milestone):
implement → simplify → review → fmt + clippy + test → fix on red → commit → push.

---

# M8b — Vector retrieval + hybrid recall

## Goal

Three patterns deferred from M8a's borrow list now ship: query-length-adaptive BM25 sigmoid (Mem0), concurrent hybrid recall via vector + BM25 ID-merge (MemOS), spread-attenuated entity boost (Mem0). Plus the `pgvector` adapter that makes Postgres a first-class storage backend.

After M8b, AgentGC can compete on the retrieval-recall axis the field publishes on.

## Out of scope

- **No SQLite vector backend.** sqlite-vss / libsql add deps and platform-quirks for marginal value. SQLite stays BM25-only.
- **No graph DB.** MemOS's Neo4j path was rejected during the M8a study. Stays out forever.
- **No embedding model running in-process.** All embedders are HTTP clients (BYO embedder, mirrors BYO LLM).
- **No automatic index tuning.** Postgres `pgvector` index parameters are caller-set in the `PostgresStorage::open()` URL (default `ivfflat lists=100`).

## Phases

### M8b-A — ADRs + decisions (~half day)

Three open questions need ADRs before code:

| ADR | Question | Default lean |
|---|---|---|
| Q7 | SQLite vector backend: sqlite-vss / libsql / none? | **none** — Postgres is the production answer; SQLite stays BM25-only |
| Q8 | Embedding storage in Postgres: `vector` type vs bytes? | **`vector` type** for pgvector; SQLite keeps the existing `BLOB` |
| Q9 | Embedder trait surface: sync vs async, single embed vs batch? | **async + batch** (matches `LlmClient::complete` shape, supports per-call cost amortization) |

Files touched:
- `docs/decisions/Q7-sqlite-vector-strategy.md`
- `docs/decisions/Q8-pgvector-column-type.md`
- `docs/decisions/Q9-embedder-trait.md`

Done when: 3 ADRs committed; M8b implementation phases unblocked.

### M8b-B — Embedder trait + 3 pre-built impls (~1 day)

```rust
pub trait Embedder: Send + Sync {
    fn embed(&self, texts: Vec<String>) -> impl Future<Output = Result<Vec<Vec<f32>>, EmbedError>> + Send;
    fn dimensions(&self) -> usize;
}

pub enum EmbedError { Llm(LlmError), Transport(String), Provider(String) }

// Pre-built impls (in-tree, opt-in):
pub struct OpenAIEmbedder { /* text-embedding-3-small/large */ }
pub struct VoyageEmbedder { /* voyage-3 / voyage-large-2 */ }
pub struct AzureOpenAIEmbedder { /* via deployment name */ }
```

Files touched:
- `rust-now/agentgc-core/src/llm/embedder.rs` (new — trait + error type)
- `rust-now/agentgc-core/src/llm/embedders/{openai,voyage,azure}.rs` (new)
- `rust-now/agentgc-core/src/llm.rs` (re-exports)
- ~6 unit tests with `wiremock` covering happy path + provider errors + dimension mismatch

Done when:
- All three embedders compile and round-trip a 4-doc batch through wiremock
- `Embedder::dimensions()` returns the right value per impl
- `cargo test` green; ~180 tests total

### M8b-C — PostgresStorage adapter (~1.5 days)

```rust
pub struct PostgresStorage {
    pool: PgPool,
    embedding_dimensions: usize,
}

impl PostgresStorage {
    pub async fn open(url: &str, dimensions: usize) -> Result<Self> { /* ... */ }
}

impl Storage for PostgresStorage {
    // Same trait surface as SqliteStorage. Embedding column is
    // `vector(N)` with N = self.embedding_dimensions.
    // Vector index: ivfflat with lists = 100 by default.
}
```

Files touched:
- `rust-now/agentgc-core/src/storage/postgres.rs` (new)
- `rust-now/agentgc-core/migrations/postgres/001_init.sql` (new — mirrors SQLite migrations 1+2+3+4 collapsed)
- `rust-now/agentgc-core/Cargo.toml` (add `sqlx` postgres feature)
- `rust-now/agentgc-core/src/storage/mod.rs` (re-export `PostgresStorage`)
- ~9 contract tests run against a `testcontainers-rs` postgres container; reuse the existing `contract::*` suite verbatim — that's why the contract tests exist

Done when:
- All M7b + M8a contract tests pass against `PostgresStorage` (same suite as SQLite)
- Vector column round-trips a `Vec<f32>` losslessly
- `pgvector` cosine distance op (`<=>`) returns sensible top-k (validated by a smoke test that embeds 4 known phrases and confirms the closest match)

Risks:
- Postgres CI cost — pin `testcontainers-rs` to a specific image tag, cache the image
- pgvector extension availability in CI — use `pgvector/pgvector:pg16` image which has it pre-installed

### M8b-D — BM25 implementation + query-adaptive sigmoid (~1 day)

```rust
// rust-now/agentgc-core/src/retrieve/bm25.rs (new)
pub struct Bm25Scorer {
    k1: f64,  // default 1.5
    b: f64,   // default 0.75
}

impl Bm25Scorer {
    pub fn score(&self, query_tokens: &[&str], doc: &Memory, corpus_stats: &CorpusStats) -> f64;
}

/// Query-length-adaptive sigmoid normalization. Borrowed verbatim from
/// Mem0 `utils/scoring.py:16-40`. Different (midpoint, steepness) per
/// query token bucket prevents short queries from getting inflated
/// BM25 scores relative to long queries.
pub fn bm25_sigmoid(score: f64, query_tokens: usize) -> f64 {
    let (midpoint, steepness) = match query_tokens {
        0..=3   => (3.0, 1.0),
        4..=6   => (5.0, 0.8),
        7..=9   => (7.0, 0.6),
        10..=15 => (9.0, 0.5),
        _       => (12.0, 0.4),
    };
    1.0 / (1.0 + (-steepness * (score - midpoint)).exp())
}
```

Files touched:
- `rust-now/agentgc-core/src/retrieve/bm25.rs` (new)
- `rust-now/agentgc-core/src/retrieve/mod.rs` (new — converts existing `retrieve.rs` into a module)
- ~6 unit tests covering Okapi correctness + each token-bucket boundary

Done when:
- BM25 scoring matches the reference implementation on a 5-doc test corpus (manual oracle)
- Sigmoid produces values in `(0, 1)` for all reasonable inputs
- Each token-bucket boundary has a passing test

### M8b-E — Concurrent hybrid recall (~1 day)

```rust
// rust-now/agentgc-core/src/retrieve.rs (rewritten)
pub async fn retrieve_hybrid<S, E>(
    storage: &S,
    embedder: &E,
    scope: &str,
    query_text: &str,
    limit: usize,
) -> Result<Vec<Memory>, RetrieveError>
where S: Storage, E: Embedder
{
    let sanitized = sanitize_query(query_text);
    let q_embed = embedder.embed(vec![sanitized.clone().into_owned()]).await?[0].clone();

    // Run vector search and BM25 in parallel via tokio::join!
    let (vec_results, bm25_results) = tokio::join!(
        storage.search_by_embedding(scope, &q_embed, limit * 3),
        storage.search_by_text(scope, &sanitized, limit * 3),
    );

    // Union by Memory.id, score = 0.6 * cosine + 0.4 * bm25_sigmoid_norm
    let merged = merge_by_id(vec_results?, bm25_results?, &sanitized);
    Ok(merged.into_iter().take(limit).collect())
}
```

Plus two new `Storage` trait methods:

```rust
fn search_by_embedding(&self, scope: &str, vector: &[f32], limit: usize)
    -> impl Future<Output = Result<Vec<(Memory, f64)>>> + Send;
fn search_by_text(&self, scope: &str, text: &str, limit: usize)
    -> impl Future<Output = Result<Vec<(Memory, f64)>>> + Send;
```

Default impls for both fall back to existing `query()` so `InMemoryStorage` works without changes. `PostgresStorage` overrides with native pgvector + Postgres FTS. `SqliteStorage` overrides BM25-only (vector returns Empty).

Files touched:
- `rust-now/agentgc-core/src/retrieve.rs` (extended)
- `rust-now/agentgc-core/src/storage/mod.rs` (two new trait methods + defaults)
- `rust-now/agentgc-core/src/storage/{in_memory,sqlite,postgres}.rs` (overrides)
- `rust-now/agentgc-core/src/storage/contract.rs` (~5 new shared tests)
- `rust-now/agentgc-core/src/agent.rs` (`AgentGC::retrieve_hybrid()` handle method)

Done when:
- A 4-doc corpus with one exact-keyword match and one semantic match returns both in top-k regardless of query phrasing
- The 0.6/0.4 weighting is documented + caller-tunable via `RetrieveConfig`
- ~190-195 tests total

### M8b-F — Spread-attenuated entity boost (~half day)

Borrow Mem0's formula `boost = 1.0 / (1.0 + 0.001 * (n - 1).pow(2))` where `n` is how many memories share an entity tag. High-frequency tags ("user", "agent") get penalized; rare tags (specific names, IDs) get full boost.

This rolls into the `diversity` component of the M7b score, so it's a `Memory::score` extension, not a new component. Documented in `Memory::score` rustdoc.

Files touched:
- `rust-now/agentgc-core/src/memory.rs` (extend score function)
- `rust-now/agentgc-core/src/memory.rs` (~3 new tests)

Done when:
- A row tagged `["user"]` (n=1000) scores measurably lower on diversity than a row tagged `["dr_chen"]` (n=3)
- ~195-200 tests total

### M8b-G — Quality gate + docs (~1 day)

Cumulative simplifier + reviewer pass on the full M8b diff (`047792f..HEAD-of-M8b`). Then:
- PLAN.md M8b section
- README.md update — flip "🔜 next" to "✅ shipped" for M8b row
- competitor-comparison.md — three new rows (Vector retrieval / Hybrid recall / Calibrated retrieval) all `✅` for AgentGC

Done when:
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --lib` all green
- ~200 tests total
- HEAD on origin/main

### M8b risks

| Risk | Mitigation |
|---|---|
| `pgvector` extension version skew between dev / CI / production | Pin to `pgvector/pgvector:pg16` testcontainer; document the minimum extension version in README |
| BM25 corpus statistics drift across query/save | Recompute IDF lazily on each query — small corpora make this cheap |
| Embedder cost on test runs | Tests use `wiremock` against canned embedding responses; no real API calls in CI |
| Postgres adapter introduces async-trait bound issues | Native AFIT (Rust 1.95+) handles this; same pattern as `SqliteStorage` |

---

# LongMemEval benchmark run (~2 days, after M8b)

## Goal

Public R@5 number on the field-standard retrieval-recall benchmark. Target **≥ 80%** with M8b's hybrid retrieval. Below 70% = the M8b implementation needs revision; above 90% = we're competitive on the social-currency axis.

## Why this matters

Every system in our comparison matrix has a published number. We don't. After M8b ships, we either match the field or face a credibility gap. Better to measure honestly than to skip.

## Phases

### LME-A — Harness + dataset (~half day)

```rust
// rust-now/agentgc-core/examples/longmemeval.rs (new)
fn main() {
    let split = std::fs::read_to_string("benchmarks/lme_split_50_450.json").unwrap();
    let data = std::fs::read_to_string("benchmarks/longmemeval_s_cleaned.json").unwrap();
    // Parse, filter to held-out 450 (or dev 50 for tuning runs).
    // For each conversation: extract every user/assistant turn into AgentGC.
    // For each question: retrieve top-5, check if labeled session is in top-5.
    // Emit R@5, R@10, NDCG@10, per-question-type breakdown.
}
```

Files touched:
- `rust-now/agentgc-core/examples/longmemeval.rs` (new)
- `rust-now/agentgc-core/benchmarks/lme_split_50_450.json` — copied verbatim from mempalace so our held-out 450 are bit-for-bit identical to theirs
- Dataset itself: download script writes to `/tmp/longmemeval-data/`

Done when:
- Harness runs end-to-end on the dev 50 questions in under 5 minutes
- Output matches mempalace's results format (R@5, R@10, NDCG@10, per-type)

### LME-B — Tune on dev (~half day)

Run the harness against the **50 dev questions** repeatedly, varying:
- Embedder choice (OpenAI text-embedding-3-small vs Voyage-3 vs BGE)
- Hybrid weighting (0.6/0.4 default vs 0.7/0.3 vs 0.5/0.5)
- BM25 token-bucket boundaries
- Top-K candidate fetch (limit*3 vs limit*5 default)

Pick the configuration that maximizes R@5 on dev. **Do not look at held-out 450 yet** — touching it before the configuration is locked contaminates the publishable score.

Done when:
- A locked `RetrieveConfig` with measured-best parameters
- Dev-50 R@5 logged in `docs/validation/<date>-longmemeval-dev.md`

### LME-C — Single held-out run (~half day)

Run the locked configuration against the held-out 450 **exactly once**. Record the score with full disclosure of:
- Which embedder was used
- Was an LLM rerank in the loop? (We say no — pure retrieval)
- Per-question-type breakdown
- Reproduction command

Files touched:
- `docs/validation/<date>-longmemeval-held-out.md` — the publishable result

Done when:
- Score reported truthfully, including methodology
- README.md updated with the headline number
- competitor-comparison.md gets a new "AgentGC LongMemEval R@5" row

### LME-D — Disclose (~half day)

Match mempalace's "Benchmark Integrity" disclosure pattern. State exactly:
- What we tuned on dev (the configuration parameters above)
- What we measured on held-out (the 450 we never touched until the lock)
- Whether an LLM rerank was used (no, for the headline number; possibly yes as a supplementary "with rerank" number)
- The embedder + model used
- Reproduction command

Done when:
- The disclosure section is in the validation doc, no hand-waving
- A reviewer can reproduce the number with the documented commands

## LongMemEval risks

| Risk | Mitigation |
|---|---|
| Score below 70% | M8b implementation issue. Investigate: which question types fail? Probably preference / single-session-assistant (mempalace's two weakest categories). |
| Score above 90% | Verify we didn't accidentally tune on held-out. Audit the split-file usage. |
| OpenAI/Voyage embedding cost on full 450 | $5-15 estimate. Acceptable. |

---

# M9 — Python wheel via maturin (~3-4 days)

## Goal

`uv add agentgc` from a fresh venv produces a working installation, and `import agentgc; agentgc.AgentGC.open(...)` runs without error.

## Out of scope

- **TypeScript bindings — defer to M9b.** uniffi doesn't generate TS natively. The decision tree (napi-rs vs WASM vs uniffi-bindgen-react-native) is its own ADR.
- **Cloud/managed mode.** M9 is the publish step only.

## Phases

### M9-A — Tooling + cross-compile (~1 day)

`agentgc-bindings/` already has the uniffi UDL. Need:
- `pyproject.toml` with `[tool.maturin]` config
- `maturin develop` works locally on macOS
- `maturin build --release --target aarch64-apple-darwin` produces a working `.whl`

Files touched:
- `rust-now/agentgc-bindings/pyproject.toml`
- `rust-now/agentgc-bindings/maturin.toml` (if needed)
- Possibly: rename `agentgc-bindings` → `agentgc-py` per ADR Q10

Done when:
- Local `maturin develop` produces an installable wheel
- `pip install <local.whl>; python -c "import agentgc"` works on macOS

### M9-B — CI cross-compile matrix (~1 day)

GitHub Actions to produce wheels for:
- `manylinux2014_x86_64`, `manylinux2014_aarch64`
- `macos-13_x86_64`, `macos-13_arm64`, `macos_universal2`
- `windows_x64`

Files touched:
- `.github/workflows/build-python-wheels.yml` (new)
- Likely: `cibuildwheel` config

Done when:
- `gh actions run build-python-wheels` produces all 6 wheels in `artifacts/`
- Wheel install + import smoke test passes in each CI matrix cell

### M9-C — TestPyPI staging (~half day)

Publish to TestPyPI first to verify the package is well-formed:

```bash
twine upload --repository testpypi target/wheels/*.whl
uv pip install --index-url https://test.pypi.org/simple/ agentgc
python -c "import agentgc; print(agentgc.__version__)"
```

Done when:
- TestPyPI accepts the upload
- Fresh `uv venv` + `uv pip install --index-url ...` works on a clean Linux container

### M9-D — Production PyPI publish + smoke test (~half day)

Promote the same wheels to production PyPI. Update README and PLAN.md.

Done when:
- `uv add agentgc` works in a fresh project
- The README "Installation" section's `uv add agentgc` command actually does what it says
- M9 row in PLAN.md flipped to ✅

### M9-E — Quickstart Python example tested live (~half day)

Take the Python example from the README and run it against live Azure gpt-5.5. Document the result in `docs/validation/<date>-python-quickstart.md`.

Files touched:
- `examples/python_quickstart.py` (new)
- Validation doc

Done when:
- The exact code block in README.md runs without modification on a fresh `uv add agentgc` install

## M9 risks

| Risk | Mitigation |
|---|---|
| `agentgc` PyPI name unavailable | ADR Q10 picks a fallback (`agentgc-py`, `agentgc-core`); register early |
| License blocker — PyPI requires explicit terms | ADR Q11 locks license at publish; coordinate with the existing `LICENSE` file |
| uniffi async constructor pattern doesn't survive packaging | Re-test `await AgentGC.open(...)` in the published wheel before flipping the roadmap |
| Cross-compile flakiness on Windows | Drop Windows from M9 if blocking; ship as M9.1 follow-up |

---

# Local Web UI (~3-4 days, after M8b)

## Goal

A read-only inspection tool for developers using AgentGC. Visualize memory state, score breakdown per row, lineage chains, sweep dry-run preview, and recent operation activity.

This is **the first daemon-shaped thing AgentGC ships**. It's a separate `agentgc-ui` crate spawned ad-hoc by the developer (`agentgc-ui --storage sqlite:///app.db`), not a long-running runtime component. The library itself stays sync + stateless.

## Out of scope

- **Mutations.** Read-only. No archive button, no manual sweep trigger from the UI.
- **Authentication.** Localhost-only by default; SSO is Enterprise tier territory.
- **Multi-tenant.** One UI instance per database.

## Phases

### UI-A — `Storage::dry_sweep` + audit ring buffer primitives (~1 day, in `agentgc-core`)

The UI needs two new core primitives:

```rust
// rust-now/agentgc-core/src/storage/mod.rs
fn dry_sweep(&self, config: &SweepConfig)
    -> impl Future<Output = Result<Vec<DrySweepRow>>> + Send;
```

```rust
pub struct DrySweepRow {
    pub memory: Memory,
    pub score: f64,
    pub component_breakdown: ScoreBreakdown,  // per-component values
    pub action: SweepAction,                  // KeepActive / Collect / Expire
}

pub struct ScoreBreakdown {
    pub frequency: f64, pub relevance: f64, pub diversity: f64,
    pub recency: f64, pub consolidation: f64, pub conceptual: f64,
}
```

Plus an opt-in audit ring buffer:

```rust
let gc = AgentGC::new(storage, llm, "model").with_audit_log(1000);
```

Records the last 1000 `extract`/`retrieve`/`consolidate`/`sweep`/`archive` operations as `AuditEntry { op, scope_or_id, ts, duration_ms }`. Pure in-process, no disk write, opt-in.

Files touched:
- `rust-now/agentgc-core/src/memory.rs` (`Memory::score_breakdown` returning `ScoreBreakdown`)
- `rust-now/agentgc-core/src/storage/mod.rs` (`dry_sweep` trait method + `DrySweepRow` type)
- `rust-now/agentgc-core/src/storage/{in_memory,sqlite,postgres}.rs` (overrides)
- `rust-now/agentgc-core/src/agent.rs` (`with_audit_log` + `audit_entries()`)
- ~5 new contract tests

Done when:
- `dry_sweep` returns the same set of "would be deleted" ids as `sweep` would actually delete
- Score breakdown components sum to the score (within float epsilon)
- Audit ring buffer is bounded and opt-in

### UI-B — `agentgc-ui` crate scaffold (~half day)

```
rust-now/
├── agentgc-core/
├── agentgc-bindings/
└── agentgc-ui/         (new)
    ├── Cargo.toml
    ├── src/
    │   ├── main.rs           — Bun-style: thin Rust HTTP server using axum
    │   ├── handlers/
    │   │   ├── scopes.rs
    │   │   ├── memory.rs
    │   │   ├── lineage.rs
    │   │   ├── sweep.rs
    │   │   └── audit.rs
    │   └── static/
    │       └── (built React SPA)
    └── ui/                   — React + Vite source
        ├── src/
        │   ├── App.tsx
        │   ├── ScopeExplorer.tsx
        │   ├── RowInspector.tsx
        │   ├── LineageTimeline.tsx
        │   └── SweepPreview.tsx
        └── ...
```

Files touched:
- `rust-now/agentgc-ui/Cargo.toml` (new)
- `rust-now/Cargo.toml` (workspace member add)
- React SPA bootstrapped from `bun create vite@latest agentgc-ui --template react-ts`

Done when:
- `cargo run -p agentgc-ui -- --storage sqlite::memory: --port 7676` boots and serves a placeholder HTML
- React build pipeline runs in CI

### UI-C — Backend handlers (~1 day)

5 endpoints, all read-only:

```
GET  /api/scopes
GET  /api/scopes/:scope/memories?status=active|archived|all&limit=...&offset=...
GET  /api/memories/:id                         → full row + score_breakdown
GET  /api/lineage/:lineage_id                  → ordered version chain
GET  /api/sweep/preview?scope=...              → DrySweepRow list
GET  /api/audit?limit=100                      → ring buffer
```

Files touched:
- `rust-now/agentgc-ui/src/handlers/*.rs`
- ~10 integration tests with `axum-test`

Done when:
- Each endpoint returns valid JSON
- A curl walkthrough hits all 5 endpoints from a populated SQLite database

### UI-D — React frontend (~1 day)

Five views:

| View | Purpose |
|---|---|
| **Scope explorer** | Tree of scopes; click to drill into memories. Status filter dropdown. |
| **Row inspector** | Click a memory → sidebar with full content, score breakdown bar chart, recall_count, lineage_id, archive status. |
| **Lineage timeline** | Vertical version chain. Click a version → row inspector for that version. |
| **Sweep preview** | Live preview: "if you ran sweep with this config, N rows would be collected, M expired." |
| **Recent activity** | Last 100 ops as a timeline (read-only audit log). |

Files touched:
- `agentgc-ui/ui/src/*.tsx`
- Tailwind CSS for layout (per global CLAUDE.md)

Done when:
- Each view renders correctly against a populated SQLite database
- Status filter, pagination, and lineage navigation all work
- Score breakdown is a bar chart (not a number list) — the visual is the win

### UI-E — Bundle + smoke test (~half day)

- `bun run build` produces static assets in `agentgc-ui/src/static/`
- `cargo run -p agentgc-ui` serves the SPA + API on the same port
- A smoke-test script populates a SQLite database, boots the UI, hits all endpoints, screenshots each view

Files touched:
- `Makefile` or `cargo xtask` recipe for "build UI release"
- `examples/seed_demo_db.rs` (new) — populates a SQLite DB with realistic test data

Done when:
- Single `agentgc-ui --storage sqlite:///path` command works end-to-end
- README has a screenshot of the UI

## UI risks

| Risk | Mitigation |
|---|---|
| "No daemon" rule violation | UI is a separate crate, opt-in, ad-hoc spawn. The library runtime stays sync. Documented clearly. |
| React + Vite + Tailwind add `node_modules` weight | Acceptable — UI is a dev tool, not part of the production install. The Rust binary is what ships in production. |
| Audit ring buffer has thread-safety concerns | `Arc<Mutex<VecDeque<AuditEntry>>>` — same pattern as `InMemoryStorage`. Tests cover concurrent writes. |
| Score breakdown calculation in `dry_sweep` adds memory pressure | Same Q6-ADR scope-bound `~25 MB at 100k rows` analysis applies. |

---

# Sequencing diagram

```
M8b-A  ADRs ─────────────────────────────────────┐
   ↓                                             │
M8b-B  Embedder trait ────┐                      │
M8b-C  PostgresStorage ───┼─ parallelizable      │
M8b-D  BM25 + sigmoid ────┘                      │
   ↓                                             │
M8b-E  Hybrid retrieve()                         │
   ↓                                             │
M8b-F  Entity boost                              │
   ↓                                             │
M8b-G  Quality gate + docs ──────────────────────┘
   ↓
LME-A  Harness ──┐
LME-B  Tune dev ─┤── sequential, no parallelism (avoid touching held-out)
LME-C  Held-out ─┤
LME-D  Disclose ─┘
   ↓                                       ┌── M9-A → M9-B → M9-C → M9-D → M9-E
   ↓                                       │
   └─── M8b unblocks ─────────────────┬────┤
                                      │    └── UI-A → UI-B → UI-C → UI-D → UI-E
                                      │
                                      M9 and UI can parallelize after M8b
```

If two developers (or one developer with patience for two parallel tracks) run M9 + UI simultaneously: total wall time ≈ 5-7 days (M8b) + 2 days (LME) + max(3-4, 3-4) days (M9 ∥ UI) = **~10-13 days**.

If serial: **~13-17 days**.

---

# Decision log (cross-milestone)

| Decision | Rationale | Locked |
|---|---|---|
| M8b before LongMemEval | LongMemEval's 80% target requires hybrid retrieval. Running it on keyword-only would produce a number we'd have to rerun. | ✅ |
| LongMemEval before M9 | The README pitch is much stronger when "uv add agentgc; here's our 85% R@5" lands together. | ✅ |
| Local UI last | UI needs `dry_sweep` + `score_breakdown` + audit log primitives, all of which ship as part of UI-A's `agentgc-core` work. Building UI first means bouncing between core + UI changes. | ✅ |
| TypeScript bindings deferred to M9b | uniffi doesn't generate TS natively. Choosing napi-rs vs WASM is its own ADR. Don't bundle. | ✅ |
| SQLite vector backend rejected | sqlite-vss / libsql add deps and platform quirks for marginal value. Postgres is the answer. | Pending Q7 ADR |
| `pgvector` ivfflat default `lists=100` | Standard pgvector tuning for ~10k-100k rows. Caller-tunable via URL. | Pending Q8 ADR |
| Embedder trait async + batch | Matches `LlmClient::complete` shape. Batching amortizes per-call HTTP cost. | Pending Q9 ADR |
| `agentgc` PyPI name (with `agentgc-py` fallback) | Preferred name; ADR Q10 picks fallback if taken. | Pending Q10 ADR |
| Local UI is opt-in dev tool, not runtime daemon | Library stays sync + stateless. UI is `agentgc-ui` crate, ad-hoc spawn. | ✅ |

---

# Cumulative risk register

| Risk | Phase | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| pgvector image not available in CI | M8b-C | Low | Medium | Use `pgvector/pgvector:pg16` testcontainer |
| Embedder cost in tests | M8b-B | Medium | Low | wiremock with canned responses |
| LongMemEval below 70% | LME-C | Medium | High | Investigate per-type breakdown; M8b iterate |
| LongMemEval contamination (held-out tuned on) | LME-B/C | Low | High | Lock dev-only iteration loop, audit at LME-C |
| `agentgc` PyPI name taken | M9-A | Medium | Low | Q10 ADR picks fallback |
| TypeScript bindings under-baked at M9 | M9 scope | Low | Low | Explicitly deferred to M9b |
| UI ships first daemon | UI scope | Certain | Low | Already accepted; clearly scoped as opt-in dev tool |
| Audit ring buffer perf | UI-A | Low | Low | Bounded `VecDeque`, no disk write |

---

# Done definition for the bundle

All four boxes checked when:

- [ ] M8b — vector retrieval (`PostgresStorage` + hybrid recall + adaptive sigmoid + entity boost) ships with ~200 tests passing
- [ ] LongMemEval ≥ 80% R@5 on held-out 450, disclosed honestly in `docs/validation/<date>-longmemeval-held-out.md`
- [ ] M9 — `uv add agentgc` works from a fresh venv on macOS + Linux + Windows
- [ ] Local UI — `agentgc-ui --storage sqlite://path` boots, all 5 views render correctly, README has a screenshot

Estimated total: **~13-17 focused days serial, ~10-13 days with M9 + UI parallelized.**

---

*Ready to execute when the user gives the go.*
