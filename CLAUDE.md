# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Hard rules — do not violate

### No dead code — wire it or delete it

If a function, constant, prompt, or feature exists in the source tree but is not exercised by the public API or by an active test, it is dead. Dead code is forbidden:

- **Wire it** — if a measurable benchmark / regression test demonstrates a lift, fold the feature into the relevant single-method-per-category surface (e.g. into `recall` / `extract` / `consolidate` / `sweep`) unconditionally or behind a config knob.
- **Delete it** — if no test demonstrates a lift, or if a benchmark proves it regresses scores, remove it. Including its helpers, its constants, and its tests.

A single `#[allow(dead_code)]` is a code smell. A `#[cfg(test)] pub(crate)` test scaffolding wrapper that exists only because tests need it is fine; an unused production function with `#[doc(hidden)]` is not. The library is a sharpened weapon, not a museum of half-finished ideas.

When in doubt: bench it. If it doesn't move the needle, delete it.

### Every test run gets a live-monitor command

When the assistant kicks off any long-running test, benchmark, or background job, the SAME response that announces the launch must include the exact command to tail the live log. Format:

```sh
tail -f <absolute log path>
```

No extra ceremony. The user must never have to ask "what's the path?" — it's part of every launch announcement, every time.

### One public method per category — no variants, no choices

memgc exposes exactly **one** public method per primitive. No `*_basic` / `*_advanced` / `*_v2` variants. No "pick the right one for your use case" branching. The library is a sharpened weapon, not a toolbox.

| Category | The one public method |
| --- | --- |
| Open / construct | `MemGC.open(path)` |
| Extract (write atomic facts) | `extract(messages)` |
| Compress (YAML snapshot) | `consolidate(messages)` |
| Forget (decay GC) | `sweep()` |
| Search + answer (agentic spearhead) | `answer(question) → Answer` |

**Why:** focus optimization. Three retrieve variants split engineering effort three ways and each ended up mediocre. One method gets every tuning knob, every prompt iteration, every benchmark, every regression test. The goal for each is **best-in-world for its category**, not "configurable."

**How to apply:**
- Adding a new public method? First ask: does an existing method already cover this? If yes, fold the new functionality in (or expose via a config struct), don't add a sibling.
- Internal helpers are fine — single-underscore (`_recall`, `_build_pool`) is allowed. The rule is about the *public* API surface.
- When optimizing, every change goes into the one public method. Never branch into "fast path / slow path" public methods — `answer()` always runs the full PRISM loop; if a faster behavior is needed, fold it into PRISM internals.
- Removing a method is not a breaking change to avoid; we'll bump major version when needed. Sharpening trumps backwards-compat.

This is why `recall()` was made private (`_recall()`) and merged into `answer()`'s pipeline in v0.2 — the merge gave us one search+answer entry point with a stable `Answer` return type, instead of two methods with different return shapes.

### Long-running monitoring: single-pane dashboard, never split views

For any long-running process (benchmark, ingestion, training, build), the user must see **progress + score/metric tally + errors in ONE refreshing screen**. Never tell the user to tail two files at once or watch the bench in one window and `ls` results in another.

The repo's helper is `scripts/bench-watch <project_name>` — refreshes every 2s with progress line + score breakdown by category + extract-failure count + latest error. Extend it (don't replace it) when adding new bench types.

### Bench output must report Tokens and Latency

Every bench run's `=== FINAL ===` block MUST include total tokens used and per-question latency p50 alongside the score breakdown. Mirror Mem0's reporting format:

```
=== FINAL ===
Overall: NN/81 (XX.X%)
  multi-hop    N/11 (XX.X%)
  single-hop   N/44 (XX.X%)
  temporal     N/26 (XX.X%)
Tokens (per Q):  in=XXXX  out=XXX  total=XXXX
Latency (per Q): p50=X.XXs  p95=X.XXs
Elapsed: XXXX.Xs
```

Why: comparing against Mem0 / MemMachine / Backboard requires apples-to-apples (their reports always include tokens and latency p50). A score number alone is meaningless without the cost per query.

How: instrument the answerer + judge + recall LLM calls to count tokens (most provider responses include `usage` fields). Track per-question wall time. Print summary at end. Update `examples/locomo_conv1.rs` first; later bench scripts inherit the pattern.

### Solution recommendations: power first, pricing later

When suggesting code changes, model choices, agent architectures, prompt
improvements, or any other lift to capability, **always recommend the most
powerful and effective method first**. Ignore token cost, latency, and dollar
pricing in your default suggestion. Do not lead with cheaper alternatives, do
not pre-emptively gate ideas on cost, do not say "but this is expensive" as
if that's a reason to deprioritize the strongest option.

Examples of right defaults:

- "Run majority vote across 8 generations" — right.
  "Maybe 3 to save tokens" — wrong unless asked.
- "Multi-query expansion with 8 variants per sub-Q" — right.
  "3 variants to keep costs down" — wrong unless asked.
- "Use GPT-5.5 for every step including bulk filtering" — right.
  "GPT-4o-mini for cheap calls" — wrong unless asked.
- "Knowledge graph + multi-hop traversal" — right when most-powerful matters.
  "Skip — too expensive" — wrong unless asked.

The user explicitly opts into cheaper variants when they want them. The
default posture is: **maximize accuracy and capability; cost optimization is
a separate, opt-in concern.**

### Default reply length: 1–2 sentences

When the user asks a question, answer in **1 or 2 sentences**. Do not bullet, do not section, do not pre-amble. Only expand when the user explicitly asks for detail — e.g. "explain", "in detail", "walk me through", "why" with a follow-up like "in depth".

If the answer genuinely cannot fit in 2 sentences (multi-step procedure, code change, table of options), give the shortest possible version first, then offer to expand: "Want the long version?"

### Python tooling: `uv` only. `pip` is FORBIDDEN.

We use **`uv`** for all Python operations in this repository, in docs, in examples, in commit messages, and in chat suggestions.

| Forbidden | Use instead |
| --- | --- |
| `pip install foo` | `uv add foo` (project) or `uv pip install foo` (one-off) |
| `pip install -e .` | `uv pip install -e ".[dev]"` |
| `python -m pip ...` | `uv pip ...` |
| `python script.py` | `uv run python script.py` |
| `python -m venv .venv` | `uv venv` |

This rule applies to:
- Any code we write
- Any examples in `README.md`, `PLAN.md`, `docs/`, or any other repo file
- Any quickstart snippet for end-users (the SDK pitch is `uv add memgc`, **never** `pip install memgc`)
- Any commit message, comment, or chat suggestion the assistant produces

If you catch yourself about to type `pip`, stop. Use `uv`.

### Forbidden: asking the user to do work, unless truly necessary

Don't ask the user to:
- Pick a file path, database name, or column when you can grep / inspect the filesystem yourself
- Paste data into chat that you can read off disk
- Run a command you can run via Bash
- Choose between options when you can pick a sensible default and proceed

Default to **doing the work, then reporting what you did**. Only ask the user when:
- The action is irreversible (deleting files outside `target/`, force-pushing, sending external messages)
- A real product/strategy decision the user owns (e.g. "rename the public API")
- You genuinely cannot infer intent from context

If asking would feel faster, ask yourself first whether the answer is on disk. If it is, find it.

### Refactor from Mem0 — function-level only

We are studying Mem0's source (`/Users/carrickcheah/Project/root_ai/memory/mem0/`)
and porting features that improve our 5 public methods. We do NOT clone Mem0's
shape — we keep our own API surface (`open / extract / consolidate / sweep /
answer`), our `Answer` dataclass return, and our PRISM agentic loop. We only
take what genuinely lifts the capability of our existing methods.

**What we take (in priority order):**

| Mem0 feature | Improves our method | Roadmap |
| --- | --- | --- |
| spaCy entity extraction (`mem0/utils/entity_extraction.py`) | `extract()` populates `memory_entity` table | **v0.3** |
| Entity filter on retrieval (JOIN before vec search) | `answer()` narrows pool by entity match | **v0.3** (paired with above) |
| Graph-edge memory (entity → entity links) | `answer()` multi-hop traversal | v0.5 |
| Update/Delete LLM logic (semantic dedup beyond hash) | `extract()` merges stale facts | v0.5 |
| `infer=False` raw insert mode | `extract()` flexibility | v0.5 |
| Score threshold cutoff | `answer()` filters low-quality hits | v0.5 |

**What we explicitly DO NOT take:**

- Multi-tenant scoping (`user_id`/`agent_id`/`run_id`) — out of scope per
  current direction (separate concern from function quality).
- Custom prompt override — fights our "one method per category" rule.
- `chat()` API shape (Mem0's `chat()` is `NotImplementedError` anyway —
  our `answer()` is strictly more capable).
- Mem0's dict-with-"results" return shape — we keep type-stable `Answer`.
- Telemetry, cloud SaaS hosting, procedural memory type.

**What memgc keeps that Mem0 lacks (do not regress these):**

- `answer()` returns synthesized text + evidence (Mem0 punts to user).
- PRISM agentic loop (Analyzer + Selector⇔Adder×3 + Generator + Verifier).
- N=7 Self-Consistency voting on the Generator step.
- Cross-encoder reranker default ON.
- `consolidate()` → YAML AgentState (no Mem0 equivalent).
- `sweep()` → calibrated decay GC (no Mem0 equivalent).
- Temporal-rule + round-up + concrete-event prompts.

**Refactor protocol:** when porting a Mem0 feature, the PR must (a) cite the
exact source file in mem0 we drew from, (b) show before/after on the
relevant LoCoMo subset, and (c) leave the 5 public methods unchanged in
signature. New capability lives behind the existing surface.

### Other locked rules

- **Python is the active implementation. Rust is parked.** All new development goes into `memgc-py/`. Do not edit `rust-now/` source, do not run benches against it, do not extend its public API. The Rust workspace stays as historical reference; treat it as read-only.
- **Python lives only under `memgc-py/`** (sibling to `rust-now/`). Use `uv` exclusively. Do not write Python anywhere else in the repo.
- **Public API is 5 methods (Python primary):** `MemGC.open(path)`, `mc.extract(messages)`, `mc.consolidate(messages)`, `mc.sweep()`, `mc.answer(question) → Answer`. Retrieval is internal (`mc._recall()`); users get evidence via `answer.memories`. The `Answer` dataclass carries `text`, `memories`, `mode`, `elapsed_s`, `tokens` and has `__str__` so `str(answer)` returns the synthesized text.
- **`mc.answer()` is the spearhead.** Every question runs the full PRISM loop (Analyzer + Selector⇔Adder×3 + Generator (N=7) + Verifier ≈ 9 LLM calls). No `mode` parameter, no auto-routing, no fast path — one method, one pipeline, no branching. If a question is simple, the loop costs ~80s; that's the price of being best-in-world for the category. Cheap variants are an opt-in extension, not a default.
- **Scaling tiers (storage backend):**
  - **Tier 1 (default, ships today)** — `sqlite-vec` + FTS5. Suitable up to ~100K-500K memories on a single machine. Used by default in `MemGC.open(path)`. Brute-force KNN, sub-second at this scale.
  - **Tier 2 (enterprise, roadmap v0.3)** — `Postgres + pgvector` + tsvector BM25. Suitable for 1M-100M memories, multi-tenant, multi-writer. Auto-migrates with `memgc_` table prefix when a Postgres URL is passed (mirrors the Rust core convention). Adds HNSW indexing for vector queries at scale.
  - **Tier 3 (massive)** — externally-hosted vector DB (Pinecone, Weaviate, Qdrant) via a pluggable `Storage` interface. Not built; would be community PR territory.
  - The same `Answer` API surface (`extract / consolidate / sweep / answer`) works across all tiers. Storage is the only thing that swaps.
- **Multi-tenancy** is not in v0.1/v0.2. Tier-2 enterprise builds add a `scope_id` column for per-tenant isolation. Until then, callers should use one DB per tenant.
- **No framework integrations** in the README or first-party examples (LangChain, LlamaIndex, etc). MemGC is intentionally framework-agnostic; integrations belong as third-party PRs.
- **No Docker, no `memgc serve` mode** unless explicitly asked. MemGC is a library that ships as a binary, not a hosted service.
- **`consolidate()` is the spearhead.** When choosing what to demo, lead with `consolidate`. `extract` and `retrieve` are supporting cast. `sweep()` is the GC pass that makes the "memory decay" claim real — see `Storage::sweep` and `MemGC::sweep`. Plus (M7a, 2026-05-04): `extract()` rejects prompt-injection patterns, `consolidate()` wraps payloads in `<relevant-memories>` tags with closing-tag escape, `retrieve()` sanitizes over-long queries, and recall is tracked per-row for M7b's scored sweep. Plus (M8a, 2026-05-04): `extract()` dedups verbatim writes via SHA-1 hash, `consolidate()` middle-truncates oversized payloads, every `Memory` row carries `status` + `version` + `lineage_id` so updates archive-not-delete and `MemGC::history()` returns the full chain.
- **Repo is private** on `github.com/carrickcheah/memgc`. README image refs only render to authenticated viewers — this is expected, not a bug. Do not flip visibility without explicit user instruction.
- **Image assets live in `docs/images/`** with descriptive names. Do not create a parallel `images/` folder at the repo root — that pattern was deliberately consolidated.
- **Conventional Commits.** No `Co-Authored-By` trailer — commits must show only the human author. MemGC's commit history must not advertise AI co-authorship.

## Project context

MemGC is **self-hostable AI memory for production agents**. The
plain-English pitch (do not soften without permission):

> Your agents remember things. Over time they remember too much, get
> confused, and cost a fortune. MemGC throws away the old stuff
> intelligently — so your agents stay sharp, fast, and cheap. Runs on
> your own server.

The technical positioning underneath: a **Python-native agentic memory
library** with calibrated decay (`sweep()`), audit-trail-by-default
(version + lineage chain on every row), injection-safe `extract` /
`consolidate` / `answer`, and a built-in PRISM agentic search-and-answer
loop. The Rust core is parked. Self-hosted by design; no cloud
dependency. **`answer()` is the spearhead** — it runs Analyzer →
entity-filtered recall → Selector⇔Adder×3 → Generator (N=7
self-consistency) → Verifier and returns an `Answer` dataclass with the
synthesized text plus the supporting evidence.

Current state (2026-05-10): Python implementation v0.2 is the active
codebase at `memgc-py/`. Public API: 5 methods. Bench numbers on
LoCoMo conv-1 (lenient judge, 81 scored Qs):

- multi-hop: 8/11 (72.7%)
- temporal:  26/26 (100%)
- single-hop: 30/44 (68.2%)
- overall:   60/81 (74.1%)

v0.3 (entity index — Mem0-style) is in flight. License: Apache 2.0.
See [`PLAN.md`](PLAN.md) for milestone history and v0.3 spec, and
[`docs/decisions/`](docs/decisions/) for ADRs.

## Architecture (locked, see PLAN.md for full reasoning)

| Layer | Decision |
| --- | --- |
| **Active implementation** | **Python** at `memgc-py/`. Install: `uv add memgc`. Public surface: 5 methods. `mc.answer()` is the PRISM agentic spearhead — returns `Answer` dataclass (text + evidence + mode + tokens + elapsed_s). |
| **Rust workspace** | **Parked.** `rust-now/` is unchanged historical reference; do not edit. |
| **TypeScript bindings** | Parked alongside Rust at `rust-now/memgc-bindings/`. May be removed in future cleanup. |
| **LLM strategy** | BYO via `LlmClient` Protocol. Pre-built clients: `AzureOpenAIClient` (default), `OpenAIClient`, `DeepSeekClient`. Lazy-loads from `rust-now/.env` if not provided. |
| **Embedder** | `text-embedding-3-large` (3072-d) via Azure OpenAI by default. |
| **Reranker** | `cross-encoder/ms-marco-MiniLM-L-12-v2` via sentence-transformers. ON by default in `answer()`. |
| **Storage tiers** | Tier 1: sqlite-vec + FTS5 (default, ships today, ~500K memories). Tier 2: Postgres + pgvector + tsvector (v0.4, 1M-100M memories, with `memgc_` table prefix). Tier 3: Qdrant / Pinecone / Weaviate via `Storage` Protocol (v0.4 + community). |
| **Memory model** | Three types: `Memory` (atomic, stored), `AgentState` (YAML snapshot, generated fresh by `consolidate()`, never persisted), `Answer` (return value of `answer()`, never persisted). |
| **Tokenization** | `tiktoken` (Python). |
| **Entity index (v0.3)** | spaCy-equivalent regex extractor (Mem0 deny-lists ported). Tables `entity` + `memory_entity`. Auto-migrate on `MemGC.open()`. |

## Commands (Python — active)

```bash
cd memgc-py

# Install (use uv only — pip is FORBIDDEN per global rule)
uv sync

# Tests
uv run pytest
uv run pytest tests/test_prism.py     # one suite

# Lint + type-check
uv run ruff check
uv run mypy src/memgc

# LoCoMo bench (full 81 Qs, ~70 min on Azure GPT-5.5)
uv run python examples/locomo_conv1.py --skip-ingest --verbose

# LoCoMo bench (single category, ~15-25 min)
uv run python examples/locomo_conv1.py --category multi-hop --skip-ingest --verbose
uv run python examples/locomo_conv1.py --category temporal --skip-ingest --verbose
uv run python examples/locomo_conv1.py --category single-hop --skip-ingest --verbose

# Re-run specific Qids
uv run python examples/locomo_conv1.py --qids 6,11,40,41 --skip-ingest --verbose
```

## Commands (Rust — parked, reference only)

```bash
# Rust workspace is parked. Do not edit. These commands still work
# for the historical implementation if you need to inspect it:
cd rust-now && cargo test    # historical Rust tests (do not develop further)
```

## Workspace layout

```
memgc/
├── PLAN.md                          # source of truth for milestones + decisions
├── README.md                        # public positioning + cache-trap section
├── docs/
│   ├── images/                      # README assets
│   └── decisions/                   # ADRs for substantive decisions (Q2 lives here)
├── rust-now/                        # Cargo workspace root (unchanged)
│   ├── Cargo.toml
│   ├── rust-toolchain.toml
│   └── memgc/                       # the Rust brain — closed-source target
│       ├── Cargo.toml
│       ├── src/
│       │   ├── lib.rs
│       │   ├── schema.rs            # YAML data model — M1
│       │   ├── storage/             # M2
│       │   ├── consolidate.rs       # M3 spearhead
│       │   ├── extract.rs           # M4
│       │   ├── retrieve.rs          # M4
│       │   ├── governor.rs          # M5
│       │   └── llm.rs               # LlmClient trait + 3 pre-built clients
│       └── migrations/
│           ├── sqlite/001_init.sql
│           └── postgres/001_init.sql
├── memgc-py/                        # Python agentic implementation (ACTIVE)
│   ├── pyproject.toml               # uv-managed
│   ├── src/memgc/                   # importable: `from memgc import MemGC, Answer, Memory`
│   │   ├── memgc.py                 # main class — 5 public methods
│   │   ├── schema.py                # Memory + Answer dataclasses
│   │   ├── storage.py               # sqlite-vec + FTS5 + entity tables (v0.3)
│   │   ├── extract.py               # LLM atomicize + dedup + (v0.3) entity tag
│   │   ├── consolidate.py           # YAML AgentState snapshot
│   │   ├── sweep.py                 # decay-based GC
│   │   ├── entity.py                # v0.3 — regex entity extractor (Mem0 port)
│   │   ├── rerank.py                # cross-encoder reranker
│   │   ├── agent/
│   │   │   ├── prism.py             # PRISM agent loop
│   │   │   └── prompts.py           # 4 PRISM prompts (Analyzer/Selector/Adder/Generator) + Verifier
│   │   ├── llm/                     # azure_openai (default), openai, deepseek
│   │   └── embedding/openai.py      # text-embedding-3-large
│   ├── tests/                       # 36 tests, mypy strict clean, ruff clean
│   └── examples/locomo_conv1.py     # bench: tokens + latency + per-Q table
└── crates/                          # reserved (legacy Rust workspace expansion)
```

The Python implementation (`memgc-py/`) is the active codebase. The Rust workspace (`rust-now/`) is parked and unchanged. The deferred `rust-now/memgc-bindings/` (Rust→TS uniffi) may be removed in a future cleanup if unused.
