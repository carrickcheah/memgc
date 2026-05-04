# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Hard rules — do not violate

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
- Any quickstart snippet for end-users (the SDK pitch is `uv add agentgc`, **never** `pip install agentgc`)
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

- **No Python source code in this repo.** The Python prototype was scrapped on the Rust-first pivot. The Python *bindings* will exist later as auto-generated `uniffi` output, but no hand-written Python lives in `src/` or anywhere else.
- **No framework integrations** in the README or first-party examples (LangChain, LlamaIndex, etc). AgentGC is intentionally framework-agnostic; integrations belong as third-party PRs.
- **No Docker, no `agentgc serve` mode** unless explicitly asked. AgentGC is a library that ships as a binary, not a hosted service.
- **`consolidate()` is the spearhead.** When choosing what to demo, lead with `consolidate`. `extract` and `retrieve` are supporting cast. `sweep()` is the GC pass that makes the "memory decay" claim real — see `Storage::sweep` and `AgentGC::sweep`. Plus (M7a, 2026-05-04): `extract()` rejects prompt-injection patterns, `consolidate()` wraps payloads in `<relevant-memories>` tags with closing-tag escape, `retrieve()` sanitizes over-long queries, and recall is tracked per-row for M7b's scored sweep. Plus (M8a, 2026-05-04): `extract()` dedups verbatim writes via SHA-1 hash, `consolidate()` middle-truncates oversized payloads, every `Memory` row carries `status` + `version` + `lineage_id` so updates archive-not-delete and `AgentGC::history()` returns the full chain.
- **Repo is private** on `github.com/carrickcheah/agentgc`. README image refs only render to authenticated viewers — this is expected, not a bug. Do not flip visibility without explicit user instruction.
- **Image assets live in `docs/images/`** with descriptive names. Do not create a parallel `images/` folder at the repo root — that pattern was deliberately consolidated.
- **Conventional Commits.** No `Co-Authored-By` trailer — commits must show only the human author. AgentGC's commit history must not advertise AI co-authorship.

## Project context

AgentGC is a stateless memory-compression layer for autonomous AI agents. Pitch (do not soften without permission): *"We only fix one problem — mathematically pruning agent context so they don't hallucinate or bankrupt you."*

The headline function is `gc.consolidate(payload, llm_client, model)` — it takes a noisy 8k-token agent log and returns a dense ~140-token YAML state document.

Current state: **Rust-first production build**, milestone M1 (YAML schema) is the next code deliverable. See [`PLAN.md`](PLAN.md) for the milestone path, locked architectural decisions, and decision log.

## Architecture (locked, see PLAN.md for full reasoning)

| Layer | Decision |
| --- | --- |
| Core engine | **Rust** (closed-source binary). Workspace root: `rust-now/`. |
| Toolchain | Rust **1.95.0**, edition **2024** (pinned via `rust-toolchain.toml`). |
| Bindings | Generated via `uniffi-rs` later. Python (`uv add agentgc`) and TypeScript (`npm install agentgc`). |
| LLM strategy | **BYO** — caller passes their own LLM client. Three pre-built clients ship: `AnthropicClient`, `OpenAIClient`, `AzureOpenAIClient`. |
| Memory model | Two types: `Memory` (atomic, stored) and `AgentState` (YAML snapshot, generated fresh by `consolidate()`, never persisted). |
| Tokenization | `tiktoken-rs`. |
| Storage | SQLite by default; Postgres via auto-migration with `agentgc_` table prefix and pgvector if available. |
| Free-tier governor | 1,000 unlimited-payload uses, then payloads capped at 50,000 tokens. License key removes cap. |

## Commands

```bash
# Build
cd rust-now && cargo build

# All tests
cd rust-now && cargo test

# Single test
cd rust-now && cargo test --package agentgc-core schema::tests::yaml_round_trip

# Lint / format
cargo clippy --all-targets
cargo fmt
```

## Workspace layout

```
agentgc/
├── PLAN.md                          # source of truth for milestones + decisions
├── README.md                        # public positioning + cache-trap section
├── docs/
│   ├── images/                      # README assets
│   └── decisions/                   # ADRs for substantive decisions (Q2 lives here)
├── rust-now/                        # Cargo workspace root
│   ├── Cargo.toml
│   ├── rust-toolchain.toml
│   └── agentgc-core/                # the brain — closed-source target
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
└── crates/                          # currently empty — reserved for future workspace expansion
```

`agentgc-bindings` (uniffi) is **not** scaffolded yet. Comes in M6, when the core has a stable surface to bind.
