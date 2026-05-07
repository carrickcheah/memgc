# Ralph prompt — memgc benchmark vs Mem0 (April 2026)

> Note (2026-05-07): project being renamed `agentgc` → `memgc` for v0.1.0.
> Narrative references in this doc say `memgc`; on-disk file paths, log
> paths, Python module imports, and existing artifact filenames keep
> their original `agentgc` spelling because that's what the live
> wheels/bindings still expose. Re-spell those once the rename ships.

Run memgc through Mem0's published benchmark harness on the three
benchmarks Mem0 reported in their April 2026 release: **LoCoMo,
LongMemEval, and BEAM (1M)**.

Targets to match (Mem0 April 2026, single-pass retrieval). **BEAM 1M
is excluded from this loop — too expensive ($50-200) for now. Focus
on LoCoMo + LongMemEval.**

| Benchmark | Mem0 score | Tokens | Latency p50 |
|---|---|---|---|
| LoCoMo | 91.6 | 7.0K | 0.88s |
| LongMemEval | 93.4 | 6.8K | 1.09s |
| ~~BEAM (1M)~~ | ~~64.1~~ | — | — |

## Workspace state going in (already shipped this session)

- memgc Python binding (`/Users/carrickcheah/Project/root_ai/agentgc/rust-now/agentgc-bindings/`):
  - Tokio context fix via `async_compat::Compat`
  - `open_with_embedder()` constructor accepting Azure embedder config
  - `retrieve_hybrid()` method exposing vector + BM25 fusion
- `extract()` system prompt updated to preserve dates / named entities / quantities
- `filter_sort_paginate` lexical filter switched from substring-on-full
  to token-OR with overlap-count ranking
- Mem0 harness adapter at
  `/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/benchmarks/common/agentgc_client.py`
- `benchmarks/locomo/run.py` already accepts `--backend agentgc`
- Azure creds at `/Users/carrickcheah/Project/root_ai/ai-agents/agents/.env`

## Each iteration must

1. **Read state files** before deciding what to do:
   - `/Users/carrickcheah/Project/root_ai/agentgc/BENCHMARK_PROGRESS.md` (create if missing)
   - Latest `results/locomo|longmemeval|beam/*_results_*.json`
   - Most recent `git log --oneline -5`
2. **Activate venv + load env first**:
   ```sh
   source /Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.venv/bin/activate
   set -a && source /Users/carrickcheah/Project/root_ai/ai-agents/agents/.env && set +a
   ```
3. **Build/rebuild bindings if Rust source changed**:
   ```sh
   cd /Users/carrickcheah/Project/root_ai/agentgc/rust-now/agentgc-bindings
   maturin build --release --interpreter python
   uv pip install --force-reinstall ../../target/wheels/agentgc-0.0.4-py3-none-macosx_11_0_arm64.whl
   ```
4. **Run benchmarks** (each is a separate phase). Use `nohup ... > LOG 2>&1 &`
   for runs >10 min; use Monitor to detect completion.
5. **Append result** to `/Users/carrickcheah/Project/root_ai/agentgc/BENCHMARK_PROGRESS.md`
   with date, score, parameters, notes, log file path.
6. **Commit each fix and result** with a Conventional Commit message
   ending with the run ID.

## Phase order — one fix per iteration; do not batch

| Phase | Action | Done when |
|---|---|---|
| P1 | Verify the Rust workspace builds: `cd rust-now && cargo build --release --workspace 2>&1 \| tail -5`. Rebuild Python wheel + reinstall. Smoke import: `python -c "import agentgc; print(hasattr(agentgc.AgentGC, 'open_with_embedder'))"` must print `True`. | wheel reinstalled, smoke import succeeds |
| P2 | Update `agentgc_client.py` to use `open_with_embedder()` + `retrieve_hybrid()`. Keep sequential `extract` (no asyncio.gather) to respect Azure rate limits. | adapter rewritten |
| P3 | LoCoMo 3-Q smoke (`--max-questions 3`) on conversation 0. Top-5 must be ≥ 2/3 (the lexical-only baseline). Do NOT proceed if smoke regresses. | smoke ≥ 2/3 |
| P4 | Run full LoCoMo (10 conversations, ~300 Qs). Background it. Append result. | top_5 score recorded |
| P5 | Patch `benchmarks/longmemeval/run.py` for `--backend agentgc` (mirror locomo/run.py changes). | `--backend agentgc` accepted |
| P6 | LongMemEval 5-Q smoke. Verify non-zero score. | smoke green |
| P7 | Run full LongMemEval (500 Qs). Background. Append result. | accepted score recorded |
| P8 | Final comparison table written to `BENCHMARK_PROGRESS.md`. Output `<promise>BENCHMARK DONE</promise>`. | LoCoMo + LongMemEval scores recorded with Δ vs Mem0 |

## Per-phase workflow (mandatory)

Every phase runs through:

1. Implement the change
2. Code-simplify pass on the diff
3. Code-review pass on the diff
4. Run tests:
   - Rust: `cargo test --lib --package agentgc 2>&1 | tail -5`
   - Python: `python -c "import agentgc; print(agentgc.__version__)"`
5. If anything fails → fix → re-review → re-test (loop until green)
6. Write a clear conventional-commit message with run-id reference → commit + push
7. Only then move to the next phase

## Hard rules

- **No `pip` ever.** `uv add` / `uv pip` only.
- **No `bunx` / `npx` / `npm install`.** `bun add` / `bun run` only.
- **No `Co-Authored-By` trailer** in commits. Human author only.
- **Never use `--no-verify`** to skip git hooks.
- **Don't ask the user.** Pick a sensible default and report what was done.
- **For long benchmark runs**: `nohup ... > /tmp/agentgc-bench-{phase}.log 2>&1 &`
  + `Monitor` for completion. Don't block iterations on multi-hour runs.
- **Each phase = one commit.** Don't batch multiple phases in one commit.
- **Skip BEAM 1M.** Excluded from this loop due to cost.

## Cost expectations (your Azure)

Approximate, with Azure GPT-4o-mini equivalent:

| Phase | Compute time | $ |
|---|---|---|
| P3 (smoke) | ~2 min | <$0.50 |
| P4 (LoCoMo full) | 4-5 hrs | $5-15 |
| P7 (LongMemEval full) | 1-2 hrs | $5-15 |
| **Total** | **~6-8 hrs** | **$10-30** |

## Stopping condition

Output exactly `<promise>BENCHMARK DONE</promise>` when:
- All three benchmarks have a recorded score in `BENCHMARK_PROGRESS.md`
- The final comparison table (Mem0 vs memgc) is written
- Every commit is pushed to `origin/main`

If a phase fails repeatedly (3+ iterations on the same phase with no
forward progress), output `<promise>BENCHMARK STUCK: <one-line reason>`
instead of continuing to burn iterations.
