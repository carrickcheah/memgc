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
| Recall (read memories) | `recall()` |
| Extract (write memory) | `extract()` (use `extract_with_session_date` internally; consolidate the surface) |
| Compress (snapshot) | `consolidate()` |
| Garbage collect | `sweep()` |

**Why:** focus optimization. Three retrieve variants split engineering effort three ways and each ended up mediocre. One method gets every tuning knob, every prompt iteration, every benchmark, every regression test. The goal for each is **best-in-world for its category**, not "configurable."

**How to apply:**
- Adding a new public method? First ask: does an existing method already cover this? If yes, fold the new functionality in (or expose via a config struct), don't add a sibling.
- Internal helpers and crate-private functions are fine — `pub(crate)` is allowed for testing scaffolding. The rule is about the *public* API surface.
- When optimizing, every change goes into the one public method. Never branch into "fast path / slow path" public methods — make the one method handle the trade-off internally.
- Removing a method is not a breaking change to avoid; we'll bump major version when needed. Sharpening trumps backwards-compat.

This is why `retrieve_hybrid_expanded` was renamed to `recall` and the lexical/hybrid public functions were deleted in commit a1667f7+. Future categories (e.g. a future `summarize`) follow the same rule.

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

### Other locked rules

- **Python is the active implementation. Rust is parked.** All new development goes into `memgc-py/`. Do not edit `rust-now/` source, do not run benches against it, do not extend its public API. The Rust workspace stays as historical reference; treat it as read-only.
- **Python lives only under `memgc-py/`** (sibling to `rust-now/`). Use `uv` exclusively. Do not write Python anywhere else in the repo.
- **Public API is 5 methods (Python primary):** `MemGC.open(path)`, `mc.extract(messages)`, `mc.consolidate(messages)`, `mc.sweep()`, `mc.answer(question) → Answer`. Retrieval is internal (`mc._recall()`); users get evidence via `answer.memories`. The `Answer` dataclass carries `text`, `memories`, `mode`, `elapsed_s`, `tokens` and has `__str__` so `str(answer)` returns the synthesized text.
- **`mc.answer()` is the spearhead.** It auto-routes simple questions (Yes/No, single-fact) to a 1-LLM-call fast path and complex questions (multi-hop, "in common", "ideal") to the full PRISM loop (Analyzer + Selector⇔Adder×3 + Generator + Verifier ≈ 9 LLM calls). Default `mode="auto"`; bench scripts pass `mode="agentic"` for apples-to-apples comparisons.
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

The technical positioning underneath: a Rust-core memory library with
calibrated decay (6-component weighted score + half-life), audit-trail-
by-default (version + lineage chain on every row), injection-safe
extract / consolidate / retrieve, and concurrent hybrid recall (vector
+ BM25). Self-hosted by design; no cloud dependency. The `consolidate`
function is the spearhead — it takes a noisy 8k-token agent log and
returns a dense ~140-token YAML state document.

Current state: **v0.0.1 shipped on PyPI** (2026-05-05). M1 through M9
+ Local UI all green. LongMemEval R@5 = 0.984 on the 450-question
held-out split. License: Apache 2.0 across the workspace. See
[`PLAN.md`](PLAN.md) for the milestone history,
[`ROADMAP_PROGRESS.md`](ROADMAP_PROGRESS.md) for the current bundle
state, and [`docs/decisions/`](docs/decisions/) for ADRs.

## Architecture (locked, see PLAN.md for full reasoning)

| Layer | Decision |
| --- | --- |
| Core engine | **Rust** (closed-source binary). Workspace root: `rust-now/`. |
| Toolchain | Rust **1.95.0**, edition **2024** (pinned via `rust-toolchain.toml`). |
| Python (primary) | First-class agentic memory at `memgc-py/`. Install: `uv add memgc`. Public surface: 5 methods. `mc.answer()` is the PRISM agent spearhead. Returns `Answer` dataclass (text + evidence + telemetry). |
| Rust core | **Parked.** `rust-now/memgc/` is unchanged historical reference. Not under active development. |
| TypeScript bindings | Generated via `uniffi-rs` from `rust-now/memgc-bindings/` (parked alongside Rust). |
| LLM strategy | **BYO** — caller passes their own LLM client. Three pre-built clients ship: `AnthropicClient`, `OpenAIClient`, `AzureOpenAIClient`. |
| Memory model | Two types: `Memory` (atomic, stored) and `AgentState` (YAML snapshot, generated fresh by `consolidate()`, never persisted). |
| Tokenization | `tiktoken-rs`. |
| Storage | SQLite by default; Postgres via auto-migration with `memgc_` table prefix and pgvector if available. |
| Free-tier governor | 1,000 unlimited-payload uses, then payloads capped at 50,000 tokens. License key removes cap. |

## Commands

```bash
# Build
cd rust-now && cargo build

# All tests
cd rust-now && cargo test

# Single test
cd rust-now && cargo test --package memgc schema::tests::yaml_round_trip

# Lint / format
cargo clippy --all-targets
cargo fmt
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
├── memgc-py/                        # Python agentic implementation (PRISM)
│   ├── pyproject.toml               # uv-managed
│   ├── src/memgc/                   # importable: `from memgc import MemGC`
│   │   ├── memgc.py                 # main class
│   │   ├── storage.py               # sqlite-vec
│   │   ├── extract.py / recall.py / consolidate.py / sweep.py
│   │   ├── agent/prism.py           # PRISM (Analyzer + Selector + Adder + Generator)
│   │   ├── llm/                     # azure_openai, openai, deepseek
│   │   └── embedding/openai.py
│   ├── tests/
│   └── examples/locomo_conv1.py     # benchmark with tokens + latency
└── crates/                          # reserved for future Rust workspace expansion
```

The Rust core (`rust-now/memgc/`) is unchanged and stable. The Python implementation (`memgc-py/`) is an independent codebase — both share the public API surface (`extract` / `recall` / `consolidate` / `sweep`) and brand. Python adds `answer()` as the agentic-RAG differentiator (PRISM-based: 4 prompted agents in a 3-iteration Selector⇔Adder loop). The deferred `rust-now/memgc-bindings/` (Rust→TS uniffi) is unrelated to `memgc-py/` and may be removed in a future cleanup if not used.

## Python commands (memgc-py/)

```bash
cd memgc-py

# Install (use uv only — pip is FORBIDDEN per global rule)
uv sync

# Run tests
uv run pytest

# Run LoCoMo benchmark
uv run python examples/locomo_conv1.py
```
