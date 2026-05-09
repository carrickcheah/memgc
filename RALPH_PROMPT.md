# Ralph prompt — improve memgc LoCoMo conv-1 above strict-judge baseline

Run Steps 1 → 4 sequentially. Each step has a clear decision rule.
Stop when the stopping condition fires.

## Locked baseline (STRICT judge, 2026-05-09)

```
Overall: 59/81 (72.8%)
  multi-hop    4/11 (36.4%)
  single-hop   32/44 (72.7%)
  temporal     23/26 (88.5%)
```

Real weak spot: multi-hop (36%) and single-hop (72%). Temporal is
already strong (88%). Strict judge stays — do not soften.

DB at `/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.memgc-bench-dbs/locomo_1_rust_v1.db`,
scope `locomo_1_rust_v1`, 365 memories. Do not re-ingest.

## Hard rules

- CLAUDE.md is source of truth. Strict judge stays.
- One commit (or revert) per step.
- Failed experiments are deleted, not commented.
- Every test run announces `tail -f <log>`.
- Decision rule: keep only if Overall ≥ baseline + 2pt
  (above ±5pt single-run noise band).

## Step 1 — Lock down the baseline (run 3×)

Goal: get mean ± stddev so improvements above noise are detectable.

Run the existing strict-judge bench 3 times against the existing DB,
**no code changes**:

```bash
cd /Users/carrickcheah/Project/root_ai/memgc/rust-now
set -a && source .env && set +a
for i in 1 2 3; do
  nohup cargo run --release --example locomo_conv1 \
    > /tmp/locomo-baseline-$i.log 2>&1
  grep -A 6 "=== FINAL ===" /tmp/locomo-baseline-$i.log
done
echo "tail -f /tmp/locomo-baseline-1.log"
```

Record overall and by-category mean ± stddev in
`RALPH_PROGRESS.md` under heading `Phase 1 baseline (3-run mean)`.

Decision rule: store the mean as the new baseline. If stddev > 5pt
across the 3 runs, judge variance is too high — emit
`<promise>STUCK: judge stddev > 5pt</promise>` and stop. Otherwise
proceed to Step 2.

## Step 2 — Chain-of-Note pre-step in answerer prompt

Pure prompt change. File: `rust-now/memgc/examples/locomo_conv1.rs`.

Insert a new Step 0 BEFORE the current Step 1 in the `ans_user`
format string:

```
## Step 0: READING NOTES (one line per memory)
For each memory below, write ONE line:
  M<index>: <verdict> — <fact extracted, or "n/a">

Verdicts:
  [DIRECT]      memory directly answers the question
  [PARTIAL]     memory contains a fact that contributes to the answer
  [IRRELEVANT]  memory is about a different topic, person, or time
  [CONTRADICTS] memory contradicts another memory's claim

Write a note for EVERY memory before proceeding. Do not skip.
```

Update the closing line `"Work through Steps 1-7"` → `"Work through
Steps 0-7"`.

**Do NOT touch Step 7.** The "I don't have enough information"
abstain rule already failed once (-6pt, 2026-05-09).

Build, test, decide:

```bash
cd /Users/carrickcheah/Project/root_ai/memgc/rust-now
cargo fmt && cargo build --release --example locomo_conv1 2>&1 | tail -3
set -a && source .env && set +a
nohup cargo run --release --example locomo_conv1 > /tmp/locomo-rust-recall.log 2>&1 &
echo "tail -f /tmp/locomo-rust-recall.log"
```

## Step 3 — Decide on CoN (Step 2 result)

Wait for `=== FINAL ===`. Compare against Step 1's mean.

- If Overall ≥ Step 1 mean + 2pt: KEEP. Commit:
  `feat(prompt): chain-of-note pre-step lifts conv-1 by Xpt`.
  Emit `<promise>BASELINE BEATEN: best=X.X% at Step 2 CoN</promise>`
  and stop.
- Otherwise: REVERT (delete the Step 0 block, restore "Steps 1-7").
  Proceed to Step 4.

## Step 4 — Cross-encoder reranker (top-50 → top-10)

Heavier change. Files:

- `rust-now/Cargo.toml` — add `ort = "2.0"` (or current 2.x release)
  to `[workspace.dependencies]`, then to `memgc/Cargo.toml`
  `[dependencies]`.
- `rust-now/memgc/src/retrieve/rerank_ce.rs` (NEW) — load
  `ms-marco-MiniLM-L-6-v2` ONNX model (~90 MB). Expose
  `pub fn score(query: &str, candidates: &[&str]) -> Vec<f32>`.
  Lazy-init the session via `OnceLock`. Tokenizer: use
  `tokenizers` crate to load HF tokenizer.json bundled alongside
  the model.
- `rust-now/memgc/src/retrieve/mod.rs` — after `merge_by_id_n`, run
  the reranker over the top-50 merged memories, sort by CE score
  descending, then take `config.limit` (which is 50 in conv1, but
  set conv1 to 10 for the test run).
- `rust-now/memgc/examples/locomo_conv1.rs` — change
  `const TOP_K: usize = 50` → `10` (the reranker reduces 50 → 10
  high-quality candidates for the answerer).

Model location convention:
`/Users/carrickcheah/Project/root_ai/memgc/rust-now/.models/ms-marco-MiniLM-L-6-v2/`
with `model.onnx` + `tokenizer.json`. Download via:

```bash
mkdir -p /Users/carrickcheah/Project/root_ai/memgc/rust-now/.models/ms-marco-MiniLM-L-6-v2
cd /Users/carrickcheah/Project/root_ai/memgc/rust-now/.models/ms-marco-MiniLM-L-6-v2
curl -L -o model.onnx https://huggingface.co/cross-encoder/ms-marco-MiniLM-L-6-v2/resolve/main/onnx/model.onnx
curl -L -o tokenizer.json https://huggingface.co/cross-encoder/ms-marco-MiniLM-L-6-v2/resolve/main/tokenizer.json
```

Build, test, decide:

```bash
cd /Users/carrickcheah/Project/root_ai/memgc/rust-now
cargo fmt && cargo build --release --example locomo_conv1 2>&1 | tail -3
set -a && source .env && set +a
nohup cargo run --release --example locomo_conv1 > /tmp/locomo-rust-recall.log 2>&1 &
echo "tail -f /tmp/locomo-rust-recall.log"
```

Decision:
- If Overall ≥ Step 1 mean + 2pt: KEEP. Commit:
  `feat(retrieve): cross-encoder reranker lifts conv-1 by Xpt`.
  Emit `<promise>BASELINE BEATEN: best=X.X% at Step 4 reranker</promise>`
  and stop.
- Otherwise: REVERT (delete `rerank_ce.rs`, remove the call from
  `recall()`, remove the `ort` dep). Emit
  `<promise>BOTH PHASES TRIED: best=<step1mean>% at strict baseline</promise>`
  and stop.

If `ort` integration fails 3+ iterations (build errors that resist
fixing, model download issues, tokenizer mismatch): emit
`<promise>STUCK: ort integration failed</promise>` and stop.

## Stopping conditions (only valid promises)

- `<promise>BASELINE BEATEN: best=X.X% at Step <2|4></promise>`
- `<promise>BOTH PHASES TRIED: best=X.X% at strict baseline</promise>`
- `<promise>STUCK: <one-line reason></promise>`

## Per-step workflow

Each step:

1. Read `RALPH_PROGRESS.md` to see what already happened.
2. Implement the step's change (smallest possible diff).
3. Run `cargo fmt && cargo build` (must succeed before testing).
4. Activate env: `set -a && source .env && set +a`.
5. Launch test in background, announce `tail -f <log>` in same response.
6. Wait for `=== FINAL ===`.
7. Parse result, compare against threshold.
8. Apply decision rule: commit (with conventional-commits message)
   OR revert (delete the change cleanly).
9. Append result to `RALPH_PROGRESS.md`.
10. Proceed to next step OR emit stopping promise.
