# MemGC Build Plan

**Status:** locked-in pivot from Python prototype to Rust-first production code.
**Workspace root:** `rust-now/`
**Toolchain:** Rust **1.95.0**, edition **2024** (pinned via `rust-toolchain.toml`).

---

## Layout

```
memgc/
├── rust-now/                         # Cargo workspace root
│   ├── Cargo.toml                    # workspace manifest
│   ├── rust-toolchain.toml           # pins 1.95.0
│   ├── memgc/                 # the brain (closed-source target)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── schema.rs             # YAML data model — M1
│   │       ├── storage/              # M2
│   │       ├── consolidate.rs        # M3 — the spearhead
│   │       ├── extract.rs            # M4
│   │       ├── retrieve.rs           # M4
│   │       ├── governor.rs           # M5
│   │       └── llm.rs                # LlmClient trait — used by M3+
│   └── memgc-bindings/             # uniffi — added in M6, NOT created yet
├── docs/                             # README assets, unchanged
├── README.md                         # positioning, unchanged for now
├── CLAUDE.md                         # operational guide, will be rewritten post-M1
└── PLAN.md                           # this file
```

`memgc-bindings` is **not** scaffolded yet. It comes in at M6, once the core has a stable surface to bind.

---

## Milestones

Each milestone has a hard "go/no-go" gate. We do not start the next milestone until the previous one's gate is green and the user has approved continuation.

### M1 — YAML schema + round-trip

**What:** Define `AgentState`, `ActiveTask`, `Artifact`, `ContextEntry` as serde structs. Round-trip tests against the canonical example from the master plan.

**Done when:**
- `cargo test --package memgc` green
- Master-plan YAML parses → struct → re-serializes → parses again, structurally equal
- Optional fields (`active_task`, empty `learned_rules`) handled with `#[serde(default)]` / `Option`
- Edge case: `relevance: 0` round-trips (it's the "drop" sentinel)

**Estimated effort:** ~80 lines + ~50 lines of tests. One sitting.

---

### M2 — Storage trait + reference adapters

**What:** Async `Storage` trait with `save`, `query`, `delete`, `touch`, `sweep` (+ default `batch_save` / `batch_delete`). Two implementations: `InMemoryStorage` (for tests) and `SqliteStorage` (sqlx, production default). Same contract suite runs against both via a shared test harness.

`sweep()` is what makes the README's "memory decay" claim real: a single call decays stale rows, expires TTLs, and collects sub-threshold importance — wrapped in a transaction in SQL adapters so concurrent writers can't slip rows past the GC.

**Done when:**
- Both adapters pass an identical set of contract tests (including 8 sweep tests)
- SQLite adapter persists across process restarts (verified by a test that opens, writes, drops the connection, reopens, reads)
- Storing an `AgentState` and retrieving by `agent_id` round-trips with full fidelity (timestamp precision included)
- `sweep()` returns deterministic `SweepStats { decayed, expired, collected }` and observably mutates the store

**Estimated effort:** ~250 lines + ~150 lines of tests.

---

### M3 — `gc.consolidate()` — THE SPEARHEAD

**What:** The headline function. Takes a payload (history), an LLM client, a model name. Sends payload to LLM with the consolidation prompt. Parses the YAML response into `AgentState`. Writes to storage. Returns the state.

**This is the riskiest milestone.** Most of the work is prompt engineering — drafting the system prompt that turns 8k-token logs into clean YAML matching our schema. Plan to spend ~60% of M3 effort on prompt iteration with a fixed test corpus of 5–10 sample agent histories.

**Done when:**
- A noisy 5k-token sample log compresses to a <500-token YAML `AgentState`
- The output deserializes without error
- A "facts preservation" test passes: 3 known facts in the input appear in `learned_rules` or `context_history` of the output
- Terminal output matches the spec: `[MemGC] Compressed N tokens into M tokens.`

**Estimated effort:** unknown — this is where the prototype-vs-production tradeoff bites. Plan ~3–10 days of prompt iteration.

---

### M4 — `gc.extract()` + `gc.retrieve()`

**What:** Supporting cast. `extract(message, scope)` writes a single distilled memory. `retrieve(query, scope, limit)` returns relevant memories — keyword search first, embeddings deferred to a stretch goal.

**Done when:**
- Extract writes a `Memory` entry; retrieve recovers it by keyword
- Scope isolation enforced (alice's memories never leak to bob's queries)
- End-to-end test: extract three messages → retrieve with a query → top-1 result is the relevant one

**Estimated effort:** ~200 lines, mostly leveraging M2 storage and M3's LLM client trait.

---

### M5 — Governor (1,000 free uses → 50k token cap → license key)

**What:** Enforce the free-tier rules in the binary.

**Done when:**
- Use counter persisted (call #1,001 trips the cap)
- Without license: payloads >50k tokens throw `Error::PayloadTooLarge` after the free-uses counter is exhausted
- With valid license key (signed JWT, public key compiled into the binary): no cap
- Tokenization uses a stable approximation (tiktoken-rs for OpenAI/Anthropic-ish counts; ±15% accuracy is fine for a *governor*)

**Estimated effort:** ~300 lines + license-key signing tooling.

---

### M6 — uniffi bindings (Python first)

**What:** Add `memgc-bindings` crate. Define UDL. Generate Python wheel.

**Done when:**
- `cd rust-now && cargo build --release && uniffi-bindgen generate ...` produces a wheel
- From a fresh `uv venv`, `uv pip install <wheel> && uv run python -c "from memgc import MemGC; ..."` works
- The Python surface matches the SDK example in the master plan: `gc.consolidate(agent_id=..., payload=..., llm_client=..., model=...)`

**Estimated effort:** ~150 lines of UDL + binding glue. uniffi does the heavy lifting.

---

### M7a — Recall tracking + injection safety (✅ shipped 2026-05-04)

**What:** Schema groundwork for the future scored sweep, plus two
borrowed defensive measures from `mempalace` and `openclaw`. Detailed
plan: [`docs/plans/M7-scored-sweep-and-injection-safety.md`](docs/plans/M7-scored-sweep-and-injection-safety.md).

Four shipped pieces:

1. **`Memory` recall fields.** `recall_count`, `query_hashes` (cap 32),
   `recall_days` (cap 16). Caps borrowed verbatim from openclaw
   `short-term-promotion.ts:22-23`. Migration is purely additive
   (`ALTER TABLE ... ADD COLUMN ... DEFAULT`); existing databases keep
   working unchanged.
2. **Injection guard on `extract()`.** Six full-phrase patterns from
   openclaw `memory-lancedb/index.ts:194-201`. Match → `Ok(None)`,
   same shape as a SKIP. The LLM is never called for matched input —
   small cost win on top of the security win.
3. **Untrusted-data wrap on `consolidate()`.** Payload wrapped in
   `<relevant-memories>...</relevant-memories>` (matching openclaw's
   convention) with a system-prompt rule telling the model to treat
   tagged content as data, never as instructions. Closing tags inside
   the payload are neutralized with a zero-width space so a malicious
   payload cannot terminate the trusted region early.
4. **Query sanitizer on `retrieve()`.** 200-char threshold from
   mempalace `query_sanitizer.py:28`. Above the threshold, the
   sanitizer isolates the trailing question (or sentence). Below, the
   query passes through byte-identical. Documented recall cliff:
   89.8% → 1.0% R@10 in mempalace's own measurement.

**Done when:** ✅ all four phases landed in commits `711f316`,
`5d739be`, `9cd6cc2`, `ca9432d`, `e3be8e4`. 136 tests passing (was
125 pre-M7a). clippy clean. fmt clean.

---

### M7b — Scored sweep (✅ shipped 2026-05-04)

**What:** Replaces M7a's linear-decay sweep with a 6-component weighted
score borrowed from openclaw `short-term-promotion.ts:43-50`. SQL
strategy locked by [Q6 ADR](docs/decisions/Q6-scored-sweep-sql-strategy.md):
fetch in transaction, score in Rust, batch DELETE.

**Components** (each normalized to `[0, 1]`, weighted, summed):
- frequency `0.24` — `log1p(recall_count) / log1p(10)`
- relevance `0.30` — `importance`
- diversity `0.15` — `distinct query hashes / 5`
- recency `0.15` — `exp(-ln(2) · age / 14d)` (half-life decay)
- consolidation `0.10` — `distinct recall days / 16`
- conceptual `0.06` — `tags / 6`

A row scoring at or below `SweepConfig::survival_threshold` (default
`0.05`) is collected. TTL-expired rows are deleted regardless of score.

**Public API changes (breaking):**
- `SweepConfig`: drops `decay_amount`/`decay_after`/`gc_threshold`,
  adds `weights: ScoreWeights`, `half_life: Duration`,
  `survival_threshold: f64`.
- `SweepStats`: drops `decayed`, adds `scanned` so callers can compute
  survival ratio without a follow-up COUNT.
- `Memory::score(now, &weights, half_life) -> f64` — new public method.

**Done when:** ✅ ADR `cbd03d2`, implementation `dc55756`. 146 tests
passing (was 136 pre-M7b — 8 score-component tests + 1 handle test +
9 sweep contract tests rewritten in place). clippy clean. fmt clean.

**Three new defensible README claims** unlocked by M7b: curation (not
just compression), calibrated decay (no magic numbers — half-life
borrowed from openclaw), and inspectable scoring (per-component
breakdown is structurally available for future `gc.explain()`).

---

### M8a — Dedup + truncation + auditable memory (✅ shipped 2026-05-04)

**What:** Three patterns borrowed from a Letta + Mem0 + MemOS study.
All stateless, zero-LLM-cost, additive on top of M7b. Detailed plan:
[`docs/plans/M8a-dedup-truncation-archive.md`](docs/plans/M8a-dedup-truncation-archive.md).

Three shipped pieces:

1. **MD5/SHA-1 hash dedup on `extract()`.** Each `Memory` row carries a
   `content_hash` (SHA-1 hex). `extract()` checks `find_by_hash` before
   writing; on hit, returns the existing row instead of producing a
   duplicate. SQLite enforces a `UNIQUE(scope, content_hash) WHERE
   content_hash != ''` partial index for race safety. Borrowed from
   Mem0 `main.py:799-803` (they used MD5; we picked SHA-1 for
   collision-resistance edge).

2. **Middle-truncation pre-pass on `consolidate()`.** Payloads above
   50k tokens (matches M5 governor cap) get keep-30%-head-+-30%-tail
   compression with a marker before the LLM call. Failed-retry cost
   replaced with single-call success path. Borrowed from Letta's
   `middle_truncate_text`. UTF-8 boundary-walk preserves CJK and
   emoji at slice boundaries (FIX-FIRST from reviewer).

3. **Status state machine + version + lineage.** Every `Memory` row
   carries `status: MemoryStatus`, `version: u32`, `lineage_id: Uuid`.
   New `Storage::archive(id)` and `Storage::history(lineage_id)` trait
   methods. `Query::include_archived: bool` (default false). Sweep
   skips Archived rows; `find_by_hash` skips Archived rows. Audit /
   rollback / compliance unlocked at zero LLM cost. Borrowed from
   MemOS `item.py:101-119`.

**Done when:** ✅ five commits — `325a92d`, `0a6d4f6`, `8e3185b`,
`2ef5c2e`. 173 tests passing (was 146 pre-M8a). clippy clean. fmt
clean.

**Three more defensible README claims** unlocked by M8a:
- **Dedup-correct writes** — none of the seven systems in our matrix
  dedupes verbatim writes (Mem0 atomizes-and-discards, mempalace
  stores everything raw).
- **Resilient to oversized inputs** — Letta has middle-truncation
  inside a daemon; we give it as a stateless function.
- **Auditable memory** — none of the seven systems track version
  history. Compliance moat.

---

### M8b — Vector retrieval + hybrid recall (✅ shipped 2026-05-05)

**What:** PostgresStorage with native pgvector cosine, BM25 lexical
scoring with Mem0's query-length-adaptive sigmoid, and concurrent
hybrid recall that fans the two channels through `tokio::join!`.
Detailed plan:
[`docs/plans/M8b-M9-LongMemEval-LocalUI.md`](docs/plans/M8b-M9-LongMemEval-LocalUI.md).

Seven shipped pieces (one ADR set, six code milestones):

1. **ADRs Q7/Q8/Q9 locked.** SQLite vector strategy (none — BM25-only),
   pgvector column type (native `vector(N)`, not BYTEA), and the
   Embedder trait shape (async + batch, mirrors `LlmClient::complete`).

2. **`Embedder` trait + four impls.** `OpenAIEmbedder`,
   `AzureOpenAIEmbedder`, `VoyageEmbedder`, `MockEmbedder`. Native
   AFIT, no `async-trait` macro overhead. `dimensions()` getter so
   `PostgresStorage::open(url, dim)` can agree on the column size.

3. **`PostgresStorage` adapter.** Mirrors the SQLite contract; uses a
   runtime-templated `vector(__DIMENSIONS__)` column with an ivfflat
   index (`lists = 100` default per Q8 ADR). The full 32-test
   `contract::*` suite runs against a `pgvector/pgvector:pg16`
   testcontainer. Native pgvector `<=>` cosine inside
   `search_by_embedding`.

4. **BM25 + query-adaptive sigmoid.** Standard Okapi BM25 (`k1=1.5`,
   `b=0.75`, "+1 inside the log" IDF variant) with five sigmoid bands
   borrowed verbatim from Mem0 `utils/scoring.py:16-40`. Output
   normalized to `[0, 1]` so the hybrid weighting in M8b-E is
   well-calibrated.

5. **Concurrent hybrid recall.** `retrieve_hybrid()` runs
   `search_by_embedding` and `search_by_text` in parallel via
   `tokio::join!`, then ID-merges via
   `0.6 · cosine + 0.4 · bm25_sigmoid`. `RetrieveConfig` exposes the
   weights, the limit, and the candidate-pool multiplier.

6. **Spread-attenuated entity boost.** `Memory::score_with_corpus`
   takes a `TagFrequency` and attenuates the diversity component by
   tag rarity. A row tagged `["user"]` (n=1000) scores measurably
   lower than `["dr_chen"]` (n=3). Backwards-compatible: the `None`
   path reproduces `Memory::score` exactly.

7. **Quality gate + docs.** Cumulative simplifier+reviewer pass.
   Workspace test count ~268, all green.

**Done when:** ✅ commits — `050ef26` (ADRs), `1f5f44b` (Embedder),
`8688654` (PostgresStorage), `e896d20` (BM25), `2cabf82` (hybrid),
`0a7b034` (entity boost), this commit (docs). 268 tests passing
(was 173 pre-M8b). clippy clean. fmt clean.

**Three more defensible README claims** unlocked by M8b:
- **Vector retrieval out of the box** — Postgres with pgvector ships
  as a first-class storage, not a TODO.
- **Hybrid recall** — semantic + lexical concurrent fan-out
  (MemOS-style); a row hit by either channel still ranks.
- **Calibrated retrieval** — BM25 sigmoid bands keep short-query
  scores comparable to long-query scores.

### M9b — TypeScript bindings via napi-rs (✅ shipped 2026-05-05)

`bun add memgc` ships the same engine as `uv add memgc`, via a
napi-rs Node binding wrapping `memgc`. v0.0.2 ships
linux-x64-gnu only — the umbrella package bundles the .node binary
directly (single trusted-publisher pattern). macOS arm64+x64 +
Windows x64 are deferred to M9.1, when additional self-hosted
runners can build them or GitHub Actions billing is restored.

CI runs on the Azure VM self-hosted runner (`memgc-azure-runner`),
mirroring the carrickcheah/ai-contact-bun pattern. The publish
workflow uses npm OIDC trusted publishing without `--provenance`
(sigstore requires github-hosted runners for provenance signing —
re-enable in M9.1).

See [`docs/plans/M9b-npm-typescript-bindings.md`](docs/plans/M9b-npm-typescript-bindings.md)
and [`docs/plans/M9b-execution-detail.md`](docs/plans/M9b-execution-detail.md);
fresh-install validation transcript at
[`docs/validation/2026-05-05-bun-quickstart.md`](docs/validation/2026-05-05-bun-quickstart.md).

---

## Open questions (must resolve before M3)

These are decisions the master plan didn't fully answer. We resolve them in writing before we write the prompt.

### Q1 — LLM client: trait, hardcoded, or both? — ✅ Locked 2026-05-04

**Decision: trait-based plug-in interface, with three first-class pre-built implementations.**

- Define `trait LlmClient` in `memgc::llm` with a single `async fn complete(...)` method.
- Ship `AnthropicClient`, `OpenAIClient`, and `AzureOpenAIClient` as separate public types (each with its own quickstart, error notes, and test file). `OpenAIClient` and `AzureOpenAIClient` share a private HTTP helper internally — DRY internals, distinct DX externally.
- The trait does **not** expose temperature / top_p / stop_sequences — `consolidate()` controls hyperparameters internally to avoid "my temperature setting broke compression" support burden.
- v1 scope is non-streaming, no tool calling, no vision, no Anthropic prompt caching.
- API shapes verified against current official docs (Anthropic Messages API, OpenAI Chat Completions, Azure deployment URL + `api-version` query param).

### Q2 — `Memory` vs `AgentState` — one type or two? — ✅ Locked 2026-05-04

**Decision: two types.** Full reasoning in [`docs/decisions/Q2-memory-shape.md`](docs/decisions/Q2-memory-shape.md).

- **`Memory`** — atomic fact, one row per entry, persisted in storage. Written by `extract()`. Queried by `retrieve()`.
- **`AgentState`** — YAML snapshot. Generated fresh by `consolidate()` from `Memory` rows. **Not persisted.**
- Future expansion path reserved: a `PromotedMemory` tier (OpenClaw-inspired three-tier model) when consolidation is drowning in low-signal rows. Not v1.

### Q3 — Tokenization library for the governor — ✅ Locked 2026-05-04

**Decision: `tiktoken-rs`.**

- Pure Rust BPE tokenizer, runs locally, no network calls or per-call cost.
- Accurate for OpenAI/GPT, ±15% drift for Claude / Llama / etc. — sufficient because the 50k cap is policy enforcement, not billing precision.
- Used from call #1 (informational terminal output: `"compressed 8,432 tokens into 142 tokens"`); enforcement only kicks in after the 1,000-free-uses governor is exhausted.
- Public-facing docs phrase it as *"standard byte-pair-encoding token counting"* — neutral framing, no marketing dependency on OpenAI's tokenizer brand.

Rejected:
- Character-count heuristic (`tokens ≈ chars / 4`): too inaccurate; 30–40% drift on code, emoji, non-English text — unfair gate behavior.
- LLM-provider tokenization API: breaks offline-first design, adds latency to every governor check.

### Q4 — SQLite schema shape — ✅ Locked 2026-05-04

**Decision: normalized columns**, with `tags` and `metadata` as JSON columns for flexibility.

```sql
CREATE TABLE memories (
    id            TEXT PRIMARY KEY,
    scope         TEXT NOT NULL,
    content       TEXT NOT NULL,
    importance    REAL NOT NULL DEFAULT 0.5,
    tags          TEXT NOT NULL DEFAULT '[]',     -- JSON array
    created_at    INTEGER NOT NULL,                -- unix timestamp ms
    last_accessed INTEGER,
    ttl_seconds   INTEGER,
    embedding     BLOB,                            -- f32 little-endian
    metadata      TEXT NOT NULL DEFAULT '{}'       -- JSON object — extension field
);

CREATE INDEX idx_memories_scope         ON memories(scope);
CREATE INDEX idx_memories_scope_created ON memories(scope, created_at DESC);
CREATE INDEX idx_memories_scope_imp     ON memories(scope, importance DESC);
```

Composite indexes leading with `scope` because every retrieve query starts with `WHERE scope = ?`.

### Q4b — Postgres adapter design — ✅ Locked 2026-05-04

**Decision: ship a Postgres adapter alongside SQLite, using Postgres-native types when connected to Postgres.** Auto-migrate by default, opt-out flag for DBA-managed environments.

Schema mapping (SQLite → Postgres):

| Concept | SQLite | Postgres |
| --- | --- | --- |
| Primary key | TEXT | UUID |
| Timestamps | INTEGER ms | TIMESTAMPTZ |
| `tags`, `metadata` | TEXT (JSON string) | JSONB (indexable, native operators) |
| `embedding` | BLOB | `vector(768)` if pgvector available, else BYTEA |

Migrations:
- Hand-written per backend in `crates/memgc/migrations/{sqlite,postgres}/001_init.sql`
- Run via `sqlx::migrate!()` on first connect
- Default table prefix: `memgc_` (e.g., `memgc_memories`); configurable via `.with_table_prefix(...)`
- pgvector detection: try `CREATE EXTENSION IF NOT EXISTS vector`, fall back to BYTEA + Rust-side cosine similarity if permission denied
- Opt out: `.migrate(false)` builder flag for environments where DBAs run DDL manually

User permissions documented in README: `CREATE TABLE` + `CREATE INDEX` for migration only (revocable after first run); ongoing requires only `SELECT/INSERT/UPDATE/DELETE` on `memgc_*` tables.

### Q5 — What's in the consolidation system prompt?

The riskiest part of M3. Cannot be answered up front — needs iteration on a real test corpus. Plan: M3 starts with a draft prompt + 5 sample histories; iterate until "facts preservation" test passes.

---

## Conventions

| Aspect | Decision |
|---|---|
| Rust version | 1.95.0 (pinned via `rust-toolchain.toml`) |
| Edition | 2024 |
| Async runtime | `tokio` with `rt-multi-thread` |
| YAML | `serde` + `serde_yaml` |
| Time | `chrono` with `serde` feature |
| Errors | `thiserror` for typed errors at API boundaries; `anyhow` only inside binaries / tests |
| Logging | `tracing` (structured, user-visible terminal output) |
| Tokenization | `tiktoken-rs` |
| HTTP | `reqwest` (rustls, no openssl dep) |
| SQLite | `rusqlite` with `bundled` feature |
| Tests | `cargo test`; integration tests live in `memgc/tests/` |
| Commits | Conventional Commits + `Co-Authored-By: Claude Opus 4.7 (1M context)` trailer |

---

## Explicitly out of scope (deferred or never)

- Cloud API service (the hosted `api.memgc.dev` mode)
- Web UI / dashboard / memory observability
- TypeScript bindings (Python via uniffi first; TS comes after Python is stable)
- License-key issuance and payment integration (M5 is just *validation*)
- Multi-tenant memory sharing across agent fleets
- Vector embeddings for `retrieve()` (M4 is keyword-only; embeddings are a future stretch)
- Docker images and `memgc serve` mode
- LangChain / LlamaIndex / framework integrations
- **`mc.answer_smart()` auto-router (memgc-py)** — defers the "easy → recall(), hard → answer()" routing decision to a heuristic / classifier / LLM. Held until Phase 5 baseline numbers exist. If PRISM `answer()` hits ≥92% on LoCoMo, revisit with cost-per-query data: a router only earns its keep if ≥70% of traffic is single-hop (then heuristic / confidence-threshold) or if accuracy gain from per-Q routing > +2pt (then LLM router). Decision input: token + latency stats from the Phase 5 bench. **Do not build before Phase 5 ships.**

---

## v0.3 spec — entity-index "library system" (mirrors Mem0)

**Why:** flat hybrid retrieval (vec + BM25) hits a ceiling on questions like
"How did Gina promote her store?" where the gold answer requires recalling
multiple memories that don't lexically share keywords with the question.
Mem0 hits 91.6% partly because they index entities and filter on them before
semantic search. We will copy this approach.

**Scope:** add an entity-extraction step at ingest and an entity-filtered
retrieval mode at query. Same end-to-end API surface (`extract` /
`consolidate` / `sweep` / `answer`); no breaking changes.

### Schema additions

```sql
CREATE TABLE entity (
    id    INTEGER PRIMARY KEY AUTOINCREMENT,
    name  TEXT NOT NULL,        -- e.g. "Gina", "DoorDash", "dance studio"
    type  TEXT NOT NULL,        -- "person" | "place" | "organization" | "thing" | "event"
    UNIQUE(name, type)
);

CREATE TABLE memory_entity (
    memory_id  TEXT NOT NULL,
    entity_id  INTEGER NOT NULL,
    PRIMARY KEY(memory_id, entity_id),
    FOREIGN KEY(memory_id) REFERENCES memory(id) ON DELETE CASCADE,
    FOREIGN KEY(entity_id) REFERENCES entity(id)
);

CREATE INDEX idx_memory_entity_eid ON memory_entity(entity_id);
```

### Extraction approach (copy Mem0)

Mem0 uses **spaCy** (NLP library), not an LLM, for entity extraction. Cheap
and deterministic. Extracts:
- Proper nouns (capitalized multi-word: "DoorDash", "New York")
- Quoted text (titles, specific terms)
- Noun compounds (e.g. "dance studio", "online store")
- Filters out generic heads ("thing", "stuff", "item") and circumstantial
  modifiers ("solo", "team", "first") via Mem0's deny-lists.

See ``mem0/utils/entity_extraction.py`` in the Mem0 repo for the exact
deny-lists and extraction logic. We will mirror those vocabularies.

**Dependency:** ``spacy>=3.7`` plus the ``en_core_web_sm`` model (~12MB).

### Pipeline changes

```
extract.py (write side)
  for each memory text:
      memory   = Memory(text=...)
      entities = spacy_extract(text)      # NEW
      storage.insert(memory, entities)    # NEW signature

storage.py (read side)
  search_hybrid(query_embedding, query_text, k, *, entities=None)
      WHERE m.status='active'
      AND   m.id IN (SELECT memory_id FROM memory_entity
                     WHERE entity_id IN (...) )    -- if entities provided
      ORDER BY RRF score
      LIMIT k

agent/prism.py (analyzer side)
  Analyzer LLM now also returns: ``entities`` list per sub-Q
  PrismAgent passes those entities through to mc._recall(speaker=, entities=)
```

### Expected lift on LoCoMo

| Question | Today | With entity index |
|---|---|---|
| Q06 "How did Gina promote her store?" | ✗ (artist memory dropped) | ✓ — entity {Gina, store} surfaces all promotion memories |
| Q40 "Gina's favorite dance style?" | ✗ "Not Answerable" | ✓ — entity {Gina, dance} surfaces "contemporary" memory |
| Q11 "How long for Jon to open studio?" | ✗ (wrong anchor) | ✓ — entity {Jon, studio} gives all his dated milestones |
| Q44 "What do dancers in photo represent?" | ✗ wrong abstraction | ✓ — entity {dancers, photo} narrows pool |

Realistic estimate: **+10-15 pts overall** on LoCoMo conv-1, putting us in
the same band as Mem0/MemMachine/Backboard.

### Implementation milestones

1. Add ``spacy>=3.7`` + ``en_core_web_sm`` to ``pyproject.toml``.
2. Create ``src/memgc/entity.py`` mirroring Mem0's deny-lists and extraction.
3. Migrate schema: add ``entity`` + ``memory_entity`` tables. Migration runs
   automatically on ``MemGC.open()`` if tables don't exist.
4. Update ``extract.py`` to extract + persist entities per memory.
5. Update ``Storage.search_hybrid`` with optional ``entities`` filter.
6. Update ``ANALYZER_PROMPT`` to emit ``entities`` per sub-Q.
7. Update ``PrismAgent._build_pool`` to pass entities through.
8. Tests: round-trip insert/retrieve with entities, filter accuracy.
9. Re-run LoCoMo conv-1; compare to v0.2 baseline.

### Out of scope for v0.3 (defer to v0.4+)

- Knowledge-graph multi-hop traversal (entity → entity edges).
- Entity disambiguation across speakers (e.g. "Mike" might be 2 different people).
- Cross-conversation entity linking.

These add power but require significantly more engineering. v0.3 is the
minimal "copy Mem0" step.

---

## v0.3.5 spec — category tags + question-type filter

> **STATUS: REVERTED 2026-05-10** — bench regressed -7 Qs (60/81 → 53/81).
> Single-hop dropped 30/44 → 21/44. Category is too soft a signal — Analyzer
> guesses wrong on descriptive/quote/aspirational answers, narrowing the
> pool to a non-empty-but-wrong set so the empty-pool fallback never
> triggers. Code, schema column, classifier, and Analyzer field all
> deleted per the "regresses scores → remove it" hard rule. See
> `docs/logs/conv1-full-2026-05-10-53of81-v0.3.5.md` for the diagnosis.
> The spec below is preserved as a historical record of what was tried.

**Why:** v0.3 entity index closes the lexical-mismatch failure (Pattern A:
Q40 "favorite dance style" → Contemporary). It does NOT close the
"Selector picks wrong of multiple valid memories" failure (Pattern B:
Q44 "What do dancers in photo represent?" gold "performing at festival",
pred "Finding Freedom"). Both candidates were factually true; gold just
wanted a different one. The fix is to give the Selector a categorical
signal so it can distinguish "the photo's CONTEXT" from "the dance
performed in the photo".

**Scope:** add a per-memory `category` tag at write time. At query time,
the Analyzer also classifies the question type and the Selector
prefilters the pool by matching tags before its semantic pass.

### Schema additions

```sql
ALTER TABLE memory ADD COLUMN category TEXT;     -- nullable for backfill
CREATE INDEX IF NOT EXISTS idx_memory_category ON memory(category);
```

Categories (controlled vocabulary):

| Tag | Meaning | Examples |
|---|---|---|
| `event` | Something that happened, often dated | "lost his job at DoorDash", "performed at festival" |
| `preference` | Likes / dislikes / favorite | "likes contemporary dance", "prefers indoor gym" |
| `attribute` | Stable property of an entity | "Gina is a fashion designer", "Jon owns a studio" |
| `decision` | Choice / plan / commitment | "decided to start a business", "agreed to dance Friday" |
| `quote` | Direct utterance worth preserving | "It's the key to making them feel welcome" |
| `relationship` | Inter-entity connection | "Gina is Jon's friend", "they performed together" |
| `description` | Visual / sensory description | "looks graceful", "in a cozy oasis" |
| `aspiration` | Hopes / dreams / future plans | "wants to expand the studio" |

### Extraction approach (extract())

Two implementations to consider:

**Option A — LLM classification (more accurate)**
- Add 1 LLM call per session: classify each extracted fact into one of the
  8 tags. Returns `{"tag": "event"|"preference"|...}` per fact.
- Cost: +1 LLM call per session × N facts (cheap with batching).
- Benefit: high accuracy.

**Option B — Regex heuristics (cheaper)**
- Map signal words → tags:
  - "favorite/loves/prefers/likes" → preference
  - "decided/agreed/plans/will" → decision
  - "lost/started/won/performed/visited" → event
  - "is/has/owns" → attribute
  - quoted text → quote
- Cost: zero LLM. Pure regex.
- Benefit: fast. Risk: misclassification on subtle phrasing.

**Recommended: A** (per "ignore pricing, max power" rule).

### Pipeline changes

```
extract.py (write side)
  for each fact:
      classify_category_via_llm(fact_text) -> tag
      memory.category = tag
      storage.insert(memory, entities=..., category=tag)

agent/prism.py (analyzer side)
  Analyzer prompt now ALSO outputs `expected_category` per sub-Q:
    "What is X's favorite Y?" -> expected_category = "preference"
    "When did X happen?" -> expected_category = "event"
    "What do X think?" -> expected_category = "quote"|"preference"
  
  Selector pre-filter: when sub-Q has expected_category, narrow pool
  to memories with matching category BEFORE semantic Selector pass.
  
  If filter empties the pool, fall back to unfiltered (graceful).
```

### Storage API

```python
def search_hybrid(
    self,
    query_embedding: list[float],
    query_text: str,
    k: int,
    rrf_k: int = 60,
    *,
    speaker: str | None = None,
    entity_ids: list[int] | None = None,
    category: str | None = None,    # NEW
) -> list[tuple[str, float]]: ...
```

### Expected lift

| Question | Today (post-v0.3) | With v0.3.5 |
|---|---|---|
| Q44 "what do dancers in photo represent?" | ✗ "Finding Freedom" | ✓ "performing at festival" (category=event filter) |
| Q49 "what makes Gina's store special?" | ✗ "cozy and inviting space" | ✓ "space, furniture, and decor" (category=description filter) |
| Q61 "what does Jon's dance make him?" | ✗ "receive compliments" | ✓ "happy" (category=preference filter) |
| Q79 "what makes Jon a perfect mentor?" | ✗ "puts work into studio" | ✓ "positivity and determination" (category=attribute filter) |

Estimated **+4 to +6 questions** on LoCoMo conv-1.

### Implementation milestones

1. Add `category` column to memory table (nullable, backfill-friendly).
2. Add LLM-based classifier (1 call per session, classifies all facts at once).
3. Update `extract()` to populate `category` per memory.
4. Update `Storage.search_hybrid` with optional `category` filter.
5. Update `ANALYZER_PROMPT` to emit `expected_category` per sub-Q.
6. Update `PrismAgent._build_pool` to pass category through.
7. Backfill existing DB by re-classifying memory text via the same classifier.
8. Re-run LoCoMo; compare to v0.3 baseline.

### Out of scope for v0.3.5

- Multi-category facts (one memory could be both `event` AND `description`).
  Defer to v0.4 — current schema supports only one tag per row.
- Cross-category fallback ranking (if `event` filter empties, weight
  `description` next). Defer.

---

## Decision log

When something in this plan changes, log it here with a date so future-us can audit the drift.

- **2026-05-04** — Initial plan locked. Rust-first pivot from Python prototype.
- **2026-05-04** — Q1 (LLM client) locked: trait + 3 pre-built clients (Anthropic, OpenAI, AzureOpenAI). API shapes verified against official docs.
- **2026-05-04** — Q2 (Memory shape) locked: two types — `Memory` (atomic, stored) + `AgentState` (snapshot, generated). Reasoning in `docs/decisions/Q2-memory-shape.md`. OpenClaw architecture reviewed and selectively borrowed (steal/skip list in chat history).
- **2026-05-04** — Q3 (Tokenization) locked: `tiktoken-rs`, ±15% accuracy is sufficient for governor enforcement. Used informationally before the 1,000-free-uses cap; enforcement after.
- **2026-05-04** — Q4 (SQLite schema) locked: normalized columns + JSON `tags`/`metadata`, composite indexes leading with `scope`.
- **2026-05-04** — Q4b (Postgres adapter) locked: Postgres-native types (UUID, TIMESTAMPTZ, JSONB, pgvector if available with BYTEA fallback), auto-migrate on first connect, `memgc_` table prefix, opt-out flag for DBA-managed environments.
- **2026-05-05** — Q10 (TypeScript FFI mechanism) locked: **napi-rs** picked over WASM / uniffi-RN / neon. New workspace crate `memgc-bindings-napi` coexists with the uniffi (Python) crate; sqlx native syscalls work; Bun-compatible; auto-generated TS declarations. Drives M9b's crate layout and CI matrix. Full reasoning in [`docs/decisions/Q10-typescript-ffi.md`](docs/decisions/Q10-typescript-ffi.md).
