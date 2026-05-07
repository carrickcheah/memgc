# Ralph prompt — push memgc LoCoMo conv-1 from 85% to ≥92%

Test five score-improvement ideas one at a time against LoCoMo conv 1.
After each idea, if the score improves keep it; otherwise delete the
change per CLAUDE.md's "no dead code" rule. Stop when the score reaches
≥92% or all five have been tried.

## Baseline (locked in commit history as of 2026-05-08)

**85.2%** overall, 81.8% multi-hop, 86.4% single-hop, 84.6% temporal.
Achieved with: pure-Rust pipeline, `recall()` (multi-query hybrid +
LLM expansion + RRF fusion), `extract_with_session_date` resolving
relative dates, in-Rust cosine vector search on `SqliteStorage`,
elaborate 7-step answerer prompt with `reference_date`, lenient judge
prompt with PARTIAL CREDIT / DATE TOLERANCE / SAME REFERENT rules.

The 367-memory DB is already ingested at:
`/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.memgc-bench-dbs/locomo_1_rust_v1.db`
Scope: `locomo_1_rust_v1`. **Do not re-ingest** — that costs 25 min of
LLM calls. Each idea only changes recall-time or post-recall behaviour.

## Hard rules (override everything else if conflict)

- **CLAUDE.md is the source of truth.** Before each phase, re-read
  `/Users/carrickcheah/Project/root_ai/memgc/CLAUDE.md`. Especially:
  - "One public method per category — no variants, no choices"
  - "No dead code — wire it or delete it"
  - "Every test run gets a live-monitor command"
  - "Default reply length: 1–2 sentences"
- **No `pip`, `npx`, `bunx`, `pnpm`.** `uv` / `bun run` / `cargo` only.
- **No `Co-Authored-By` trailer.** Conventional Commits format.
- **Never `--no-verify`** to skip hooks.
- **Don't batch experiments.** One idea per phase, one commit (or
  revert) per phase. Mixing changes destroys causality.
- **Failed experiments are deleted, not commented out or
  `#[allow(dead_code)]`'d.** That is the difference between a
  sharpened weapon and a museum.

## Per-phase workflow

For each phase below, execute these eight steps in order:

1. **Read state**:
   - `git log --oneline -5` — confirm last commit
   - `cat /Users/carrickcheah/Project/root_ai/memgc/RALPH_PROGRESS.md`
     (create if missing) — see what already happened
2. **Implement** the phase's change. Touch the smallest possible set
   of files. Do not refactor unrelated code.
3. **Activate env**:
   ```sh
   set -a && source /Users/carrickcheah/Project/root_ai/memgc/rust-now/.env && set +a
   ```
4. **Build + test**:
   ```sh
   cd /Users/carrickcheah/Project/root_ai/memgc/rust-now
   cargo fmt
   cargo test --release -p memgc --lib -- --skip postgres 2>&1 | tail -3
   cargo build --release --example locomo_conv1 2>&1 | tail -3
   ```
   Tests must show `318 passed; 0 failed`. Build must finish.
5. **Run** conv 1 and **announce the live-monitor command** in the
   same response (per CLAUDE.md):
   ```sh
   > /tmp/locomo-rust-recall.log
   nohup cargo run --release --example locomo_conv1 \
     > /tmp/locomo-rust-recall.log 2>&1 &
   echo "PID: $!"
   ```
   Then say: `tail -f /tmp/locomo-rust-recall.log`
6. **Wait** for `=== FINAL ===` in the log via Monitor (not by polling).
   Expected duration: 12–18 min depending on Azure latency.
7. **Decide**:
   - If `Overall ≥ baseline + 1.0 point`: **keep**. Update baseline
     in this file. Run cargo fmt. Commit with a conventional-commit
     message naming the phase + score lift. Push.
   - Else: **delete**. Revert every code change in this phase. Delete
     any new files. Run `cargo build --release && cargo test --release
     -p memgc --lib -- --skip postgres` to confirm clean revert.
     Commit only if revert touches files (often it doesn't if you
     `git checkout` them). No commit if revert is clean.
8. **Append** to `/Users/carrickcheah/Project/root_ai/memgc/RALPH_PROGRESS.md`:
   ```
   ### Phase P<N> — <idea name>  (2026-MM-DD HH:MM)
   - Result: <score>/<total> = <pct>% (Δ from baseline: ±X.X)
   - By category: multi-hop X/11, single-hop X/44, temporal X/26
   - Decision: KEPT (commit <hash>) | DELETED (no commit)
   - Notes: <one line on why if surprising>
   - Log: /tmp/locomo-rust-recall.log
   ```

## Phases — one idea per phase, in this order

### P0 — Confirm baseline holds

No code change. Just run conv 1 and confirm score is ~85% (within ±2
pts of 85.2% — accommodates LLM-judge variance). If score has drifted
below 83%, **stop and investigate** before any P1+ work. The baseline
must be stable for downstream comparisons to mean anything.

### P1 — `TOP_K` 30 → 50

**File:** `rust-now/memgc/examples/locomo_conv1.rs`
**Change:** `const TOP_K: usize = 30;` → `const TOP_K: usize = 50;`
**Hypothesis:** more retrieved memories give the answerer more context;
multi-hop and "RETRIEVE_MISS" failures shrink. **Risk:** dilution —
extra noisy memories drown the right one.
**Decision rule:** keep if Overall ≥ 86.5%, else revert (single-line
revert).

### P2 — Episode clustering (MemMachine)

**File:** `rust-now/memgc/src/retrieve/mod.rs`
**Change:** in `recall()`, after `merge_by_id_n` and before the trim,
expand each top-3 memory's session-neighbors:
```rust
let trimmed: Vec<Memory> = merged.into_iter().take(3).collect();
let mut expanded = trimmed.clone();
let mut seen: std::collections::HashSet<uuid::Uuid> =
    expanded.iter().map(|m| m.id).collect();
for m in &trimmed {
    if let Some(at) = m.session_date {
        let window = chrono::Duration::hours(2);
        let neighbors = storage.query(&crate::memory::Query {
            scope: scope.to_string(),
            limit: 8,
            offset: 0,
            tags: Vec::new(),
            text: None, vector: None, include_archived: false,
            session_date_after: Some(at - window),
            session_date_before: Some(at + window),
        }).await?;
        for n in neighbors {
            if seen.insert(n.id) { expanded.push(n); }
        }
    }
}
let limited: Vec<Memory> = expanded.into_iter()
    .take(config.limit).collect();
```
**Hypothesis:** session-mate memories give the answerer richer context
on the same topic — facts that don't share keywords with the question
but are causally related (the topic-spanning fact, the date, the
attribution) get pulled in.
**Risk:** dilution if neighbors are mostly irrelevant filler.
**Decision rule:** keep if Overall ≥ 86.5%, else revert (delete the
expansion block, restore the simple `take(limit)`).

### P3 — LLM reranker (Mem0 reranker layer)

**Files:**
- New: `rust-now/memgc/src/retrieve/rerank.rs`
- Edit: `rust-now/memgc/src/retrieve/mod.rs` (call rerank inside `recall`)
**Change:** add a function `rerank_with_llm(llm, model, query,
candidates, target_k)` that:
1. Builds a single prompt: "Score each memory 0-10 for relevance to
   the question. Respond with JSON `{ "scores": [0-10, ...] }`."
2. Calls the LLM once (one round-trip for all candidates).
3. Parses scores, sorts candidates by score desc, returns top
   `target_k`.

Wire into `recall` after `merge_by_id_n`, before trim:
```rust
let limited = rerank_with_llm(llm, model, query_text, merged,
    config.limit).await.unwrap_or_else(|_| {
        // Reranker failed — fall back to fusion order
        merged.into_iter().take(config.limit).collect()
    });
```
**Hypothesis:** LLM understands semantic relevance better than RRF
+ cosine — top-K becomes "the answerer's most useful memories",
not "the most similar by embedding".
**Risk:** added LLM round-trip per query (~1-2s). If lift is < 2 pts,
not worth the latency cost — delete.
**Decision rule:** keep if Overall ≥ 86.5%, else revert (delete
rerank.rs, remove the call in `recall`, restore the simple trim).

### P4 — Additive extract (Mem0-style ADD/UPDATE/DELETE)

**Biggest change in this loop. Allocate ~1.5 days. Re-ingest required.**

**Files:**
- `rust-now/memgc/src/extract.rs` (new variant)
- `rust-now/memgc/src/agent.rs` (new MemGC method, deprecate old)
- `rust-now/memgc/examples/locomo_ingest.rs` (call new variant)

**Change:** rewrite extract to take an additional `existing: &[Memory]`
parameter. Inside, run a recall first to get top-10 existing memories
for the same scope, then build a prompt that includes those existing
memories with integer IDs (anti-hallucination remap; map UUIDs→
"0","1",...). Prompt asks the LLM to return JSON:
```json
{
  "events": [
    {"event": "ADD", "text": "...", "linked_ids": ["3"]},
    {"event": "UPDATE", "id": "5", "text": "..."},
    {"event": "DELETE", "id": "7"},
    {"event": "NONE"}
  ]
}
```
For each `UPDATE`, archive the old memory (`storage.archive(uuid)`)
and save the new one with the same `lineage_id`. For each `DELETE`,
archive only.

**Hypothesis:** memgc currently accumulates near-duplicate memories
(every "Jon plans to start a business" mention is a separate row),
which dilutes retrieval. Mem0's UPDATE/DELETE keeps memory clean →
sharper top-K.

**Risk:** prompt complexity, parse failures, archive churn. The
biggest risk: hallucinated IDs from the LLM (mitigated by the
integer remap).

**Re-ingest cost:** ~25 min of LLM calls. Required because every
chunk now does an "existing memories" recall before extracting.

**Decision rule:** keep if Overall ≥ 88%, else revert. Bigger lift
threshold because this is the biggest investment.

### P5 — Per-actor metadata (speaker-aware filter)

**Files:**
- `rust-now/memgc/src/memory.rs` (add `actor_id: Option<String>` field)
- `rust-now/memgc/src/storage/{sqlite,in_memory,contract}.rs` (column
  + filter)
- `rust-now/memgc/migrations/sqlite/00<N>_actor_id.sql`
- `rust-now/memgc/examples/locomo_ingest.rs` (pass speaker as actor_id)

**Change:** add nullable `actor_id` column. In `Query`, add an optional
`actor_id` filter. In `recall`, before retrieval, parse the question
for "What did <Name> say/do?" patterns; if matched, set the actor
filter to `Name`.

**Re-ingest cost:** ~25 min (Memory schema changed).

**Hypothesis:** "Who said X?" / "What did Jon promise?" questions get
sharper recall when restricted to the named actor's memories.

**Decision rule:** keep if Overall ≥ 86.5%, else revert (drop
migration, remove field).

## Stopping conditions

Output one of these `<promise>` markers and stop:

- `<promise>92 PERCENT REACHED at P<N></promise>` — when any phase
  produces a result ≥ 92.0%. Even if later phases would add more,
  stop here; document the path.
- `<promise>ALL PHASES COMPLETE: best=X.X% at P<N></promise>` — when
  all five phases (P0–P5) have been tested and recorded, regardless
  of final score.
- `<promise>STUCK: <one-line reason></promise>` — when the same phase
  fails 3+ iterations with no forward progress. Examples: build error
  that resists fixing, Azure outage that won't clear, etc.

## File map (full paths, since you'll need them)

- Memgc Rust source: `/Users/carrickcheah/Project/root_ai/memgc/rust-now/memgc/src/`
- Bindings: `/Users/carrickcheah/Project/root_ai/memgc/rust-now/memgc-bindings/src/`
- Examples: `/Users/carrickcheah/Project/root_ai/memgc/rust-now/memgc/examples/`
  - `locomo_conv1.rs` — recall + answerer + judge harness
  - `locomo_ingest.rs` — chunk-by-chunk ingest with retries
- DB (already ingested, 367 mems): `/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.memgc-bench-dbs/locomo_1_rust_v1.db`
- Dataset: `/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/datasets/locomo/locomo10.json`
- Env: `/Users/carrickcheah/Project/root_ai/memgc/rust-now/.env`
- Progress: `/Users/carrickcheah/Project/root_ai/memgc/RALPH_PROGRESS.md` (you create + append)

## Cost expectations

| Phase | Compute | $ | Notes |
|---|---|---|---|
| P0 | ~14 min | <$0.30 | one conv-1 run (already-ingested DB) |
| P1 | ~14 min | <$0.30 | one conv-1 run |
| P2 | ~14 min | <$0.30 | one conv-1 run |
| P3 | ~16-18 min | <$0.50 | added per-query rerank LLM call |
| P4 | ~25 + ~14 min | $1-3 | re-ingest with new extract + run |
| P5 | ~25 + ~14 min | $1-3 | re-ingest with new schema + run |
| **Total** | **~2 hrs** | **~$5** | minus failed-experiment runs |

## Reference: today's measured results

- P0 baseline (recall + elaborate prompt + lenient judge + vectors live + date res): **85.2%**
- Profile splice (P1 in earlier run): -1.2 pts (deleted)
- Question-signal boosts: -2.5 pts (deleted)
