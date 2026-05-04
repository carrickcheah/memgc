# AgentGC Build Plan

**Status:** locked-in pivot from Python prototype to Rust-first production code.
**Workspace root:** `rust-now/`
**Toolchain:** Rust **1.95.0**, edition **2024** (pinned via `rust-toolchain.toml`).

---

## Layout

```
agentgc/
├── rust-now/                         # Cargo workspace root
│   ├── Cargo.toml                    # workspace manifest
│   ├── rust-toolchain.toml           # pins 1.95.0
│   ├── agentgc-core/                 # the brain (closed-source target)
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
│   └── agentgc-bindings/             # uniffi — added in M6, NOT created yet
├── docs/                             # README assets, unchanged
├── README.md                         # positioning, unchanged for now
├── CLAUDE.md                         # operational guide, will be rewritten post-M1
└── PLAN.md                           # this file
```

`agentgc-bindings` is **not** scaffolded yet. It comes in at M6, once the core has a stable surface to bind.

---

## Milestones

Each milestone has a hard "go/no-go" gate. We do not start the next milestone until the previous one's gate is green and the user has approved continuation.

### M1 — YAML schema + round-trip

**What:** Define `AgentState`, `ActiveTask`, `Artifact`, `ContextEntry` as serde structs. Round-trip tests against the canonical example from the master plan.

**Done when:**
- `cargo test --package agentgc-core` green
- Master-plan YAML parses → struct → re-serializes → parses again, structurally equal
- Optional fields (`active_task`, empty `learned_rules`) handled with `#[serde(default)]` / `Option`
- Edge case: `relevance: 0` round-trips (it's the "drop" sentinel)

**Estimated effort:** ~80 lines + ~50 lines of tests. One sitting.

---

### M2 — Storage trait + reference adapters

**What:** Async `Storage` trait with `save`, `query`, `delete` (+ default `batch_save` / `batch_delete`). Two implementations: `InMemoryStorage` (for tests) and `SqliteStorage` (rusqlite, production default). Same contract suite runs against both via a shared test harness.

**Done when:**
- Both adapters pass an identical set of contract tests
- SQLite adapter persists across process restarts (verified by a test that opens, writes, drops the connection, reopens, reads)
- Storing an `AgentState` and retrieving by `agent_id` round-trips with full fidelity (timestamp precision included)

**Estimated effort:** ~250 lines + ~150 lines of tests.

---

### M3 — `gc.consolidate()` — THE SPEARHEAD

**What:** The headline function. Takes a payload (history), an LLM client, a model name. Sends payload to LLM with the consolidation prompt. Parses the YAML response into `AgentState`. Writes to storage. Returns the state.

**This is the riskiest milestone.** Most of the work is prompt engineering — drafting the system prompt that turns 8k-token logs into clean YAML matching our schema. Plan to spend ~60% of M3 effort on prompt iteration with a fixed test corpus of 5–10 sample agent histories.

**Done when:**
- A noisy 5k-token sample log compresses to a <500-token YAML `AgentState`
- The output deserializes without error
- A "facts preservation" test passes: 3 known facts in the input appear in `learned_rules` or `context_history` of the output
- Terminal output matches the spec: `[AgentGC] Compressed N tokens into M tokens.`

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

**What:** Add `agentgc-bindings` crate. Define UDL. Generate Python wheel.

**Done when:**
- `cd rust-now && cargo build --release && uniffi-bindgen generate ...` produces a wheel
- From a fresh venv, `pip install <wheel> && python -c "from agentgc import AgentGC; ..."` works
- The Python surface matches the SDK example in the master plan: `gc.consolidate(agent_id=..., payload=..., llm_client=..., model=...)`

**Estimated effort:** ~150 lines of UDL + binding glue. uniffi does the heavy lifting.

---

## Open questions (must resolve before M3)

These are decisions the master plan didn't fully answer. We resolve them in writing before we write the prompt.

### Q1 — LLM client: trait, hardcoded, or both?

**Options:**
- **(a)** Hardcode `reqwest` + Anthropic API in `agentgc-core`. Simplest. Loses BYO benefit.
- **(b)** Define `trait LlmClient { async fn complete(...) -> ... }`. Ship reference impls for Anthropic + OpenAI/Azure. Third parties can implement for any provider. Most flexible, slightly more code.
- **(c)** Hardcode now, refactor later.

**Recommendation:** **(b)**. The BYO-keys pitch is core to the product; the trait is ~30 lines, pays for itself immediately.

### Q2 — Are `Memory` and `AgentState` the same type?

The master plan's `AgentState` is the *output* of `consolidate()` — a structured snapshot. The Day 1 prototype's `Memory` was the *input* of `extract()` — a single distilled fact.

These are different shapes. I propose **two types**:
- `Memory` — single durable fact, written by `extract()`, queried by `retrieve()`. Stored as rows.
- `AgentState` — full snapshot returned by `consolidate()`. Composes `learned_rules`, `active_task`, and a `context_history` list (where each entry derives from one or more `Memory` rows).

`AgentState` is **not** stored as a row — it's regenerated on every `consolidate()` call from the underlying `Memory` rows + the LLM's compression. This keeps storage normalized and `AgentState` ephemeral / always fresh.

**Action:** confirm this two-type model in M1, since the schema files have to embody it.

### Q3 — Tokenization library for the governor

The 50k cap is enforced on **input payload tokens**, not LLM-billed tokens. We need approximate counts that are stable across model providers.

**Options:**
- `tiktoken-rs` (OpenAI cl100k_base): fast, accurate for OpenAI/Anthropic-ish, +/- 15% for other models.
- Character-count heuristic (`tokens ≈ chars / 4`): trivial, less accurate.

**Recommendation:** `tiktoken-rs`. Pure Rust. The 15% drift on non-OpenAI providers is well within governor tolerance.

### Q4 — SQLite schema shape

**Options:**
- **JSON-blob table:** `memories(id, scope, content_yaml)`. Flexible, no indexes on inner fields.
- **Normalized columns:** `memories(id, scope, content, importance, created_at, ...)`. Rigid, indexable on every column.

**Recommendation:** **normalized**, with one JSON column for `metadata` extension. Indexes on `scope` and `created_at` are essential for `retrieve()` performance.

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
| Tests | `cargo test`; integration tests live in `agentgc-core/tests/` |
| Commits | Conventional Commits + `Co-Authored-By: Claude Opus 4.7 (1M context)` trailer |

---

## Explicitly out of scope (deferred or never)

- Cloud API service (the hosted `api.agentgc.com` mode)
- Web UI / dashboard / memory observability
- TypeScript bindings (Python via uniffi first; TS comes after Python is stable)
- License-key issuance and payment integration (M5 is just *validation*)
- Multi-tenant memory sharing across agent fleets
- Vector embeddings for `retrieve()` (M4 is keyword-only; embeddings are a future stretch)
- Docker images and `agentgc serve` mode
- LangChain / LlamaIndex / framework integrations

---

## Decision log

When something in this plan changes, log it here with a date so future-us can audit the drift.

- **2026-05-04** — Initial plan locked. Rust-first pivot from Python prototype.
