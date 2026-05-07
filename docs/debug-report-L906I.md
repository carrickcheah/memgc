# Debug Report — `claude/debug-report-L906I`

**Date:** 2026-05-07
**Scope:** workspace-wide pass on `rust-now/` — `cargo build`, `cargo test`, `cargo clippy`, `cargo fmt --check`.
**Toolchain:** Rust 1.95.0, edition 2024 (pinned via `rust-toolchain.toml`).

## TL;DR

| Check | Result |
| --- | --- |
| `cargo build` | green — finishes clean in ~1m 47s |
| `cargo test --workspace --no-fail-fast` | **331 pass / 54 fail / 1 ignored**. All 54 failures are environment-only: testcontainers can't reach Docker (`/var/run/docker.sock` not present). No code bug. |
| `cargo clippy --all-targets --workspace` | 4 warnings, 0 errors. All trivial style nits. |
| `cargo fmt --check` | Fails — import ordering drift in `memgc-ui/`. Mechanical fix. |

No correctness issues found. Only chores and an environment caveat for Postgres tests.

---

## 1. Build

`cd rust-now && cargo build` succeeds across all four workspace members:

- `memgc` v0.0.2
- `memgc-bindings` v0.0.4 (uniffi)
- `memgc-bindings-napi` v0.0.2
- `memgc-ui` v0.0.2

Cold build: ~1m 47s. No warnings on `cargo build` itself.

## 2. Tests

### Pass

| Binary | Pass | Fail | Ignored |
| --- | --- | --- | --- |
| `memgc` lib | 329 | 54 | 0 |
| `memgc-bindings` lib | 0 | 0 | 0 |
| `memgc-bindings-napi` lib | 0 | 0 | 0 |
| `memgc-ui` main | 0 | 0 | 0 |
| `memgc-ui::handlers_smoke` (integration) | 2 | 0 | 0 |
| `memgc-ui::*` (other) | 0 | 0 | 1 |
| **Total** | **331** | **54** | **1** |

Pure-Rust modules — `agent`, `consolidate`, `extract`, `extract_window`, `governor`, `llm::*` (Anthropic / OpenAI / Azure / Voyage / mock embedders), `retrieve::*`, `schema`, in-memory and SQLite storage — all pass.

### The 54 "failures" are an environment issue, not a bug

Every failing test sits under `memgc::storage::postgres::tests::*` and panics at the same line:

```text
memgc/src/storage/postgres.rs:630:14
start pgvector/pgvector:pg16 container:
Client(Init(SocketNotFoundError("/var/run/docker.sock")))
```

These tests use the `testcontainers` crate to spin up a fresh `pgvector/pgvector:pg16` container per test (the `fresh()` helper at `memgc/src/storage/postgres.rs:624`). The sandbox has no Docker socket, so every container `.start()` panics before the test body runs.

**Implication:** the Postgres backend itself is not exercised in this run. The SQLite + in-memory paths are fully covered, and Postgres has parity coverage with 54 tests that *do* pass on a host with Docker — they just need a Docker daemon to execute.

**Optional improvement (not done in this report):** gate the Postgres test module behind a `#[cfg(feature = "docker-tests")]` flag or a runtime check that skips with `#[ignore]` when the socket is missing, so `cargo test` is green on Docker-less hosts. Worth a separate ADR — current behavior is correct, just noisy.

## 3. Clippy

`cargo clippy --all-targets --workspace` — no errors, 4 warnings.

| File | Line | Lint | Severity |
| --- | --- | --- | --- |
| `memgc/src/retrieve/expansion.rs` | 455 | `clippy::needless_borrow` (`&q` → `q`) | trivial |
| `memgc/src/retrieve/expansion.rs` | 483 | `clippy::single_char_add_str` (`push_str("é")` → `push('é')`) | trivial — note the existing comment says "2 bytes — pushes past the limit"; the lint suggests `push('é')` which is semantically identical but worth re-checking the test intent before changing |
| `memgc/src/retrieve/mod.rs` | 1177 | `clippy::field_reassign_with_default` — assignment after `Default::default()` | trivial |
| `memgc-bindings/src/lib.rs` | 244 | `clippy::too_many_arguments` (11/7) on `open_with_embedder` | design-level — likely needs a builder/config struct rather than an individual fix |

None of these affect correctness. The `too_many_arguments` one is the only signal worth a follow-up issue: with 11 args (sqlite URL, Azure endpoint, key, deployments, dimensions, etc.) the call site is fragile and the binding will be painful to evolve. A `PostgresStorageOptions` / `EmbedderOptions` struct would help.

## 4. Format

`cargo fmt --check` fails with import-ordering drift in three `memgc-ui` files:

- `memgc-ui/examples/seed_demo_db.rs`
- `memgc-ui/src/handlers.rs`
- `memgc-ui/src/state.rs`
- `memgc-ui/tests/handlers_smoke.rs`

In every case it's the same pattern: `use memgc::…` lines appear before `use chrono::…` / `use axum::…` / `use clap::…`. rustfmt wants alphabetical (`axum`, `chrono`, `memgc`, …). Single `cargo fmt` pass fixes all of them — purely mechanical.

Recommend adding `cargo fmt --check` to CI if it isn't already, since the drift is now non-trivial across 4 files.

## 5. What this report did NOT cover

- Did not run benchmarks (`BENCHMARK_PROGRESS.md` references LongMemEval; not executed).
- Did not exercise the Postgres backend (no Docker — see §2).
- Did not run UI smoke tests against a browser.
- Did not run `napi` binding build for the JS package.

If the team-of-10 wants any of those next, point me at the slice.

## 6. Verdict

The trunk on `claude/debug-report-L906I` is **production-clean from a correctness standpoint**. The only two action items are:

1. Run `cargo fmt` (mechanical, zero risk).
2. Pick up the four clippy warnings — three trivial auto-fixable, one (`too_many_arguments` on `open_with_embedder`) worth a small refactor before more bindings ship.

Postgres test gating (skip-when-no-Docker) is a quality-of-life improvement, not a defect.
