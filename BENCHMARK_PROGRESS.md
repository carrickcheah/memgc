# memgc benchmark progress vs Mem0 (April 2026)

> Note (2026-05-07): the project is being renamed `agentgc` → `memgc`
> for v0.1.0. Existing on-disk artifacts (DB filenames, log paths,
> SQL table prefixes such as `agentgc_memories`) keep their original
> names — only narrative references switch to `memgc`.

## Targets (Mem0 April 2026)

| Benchmark | Mem0 score |
|---|---|
| LoCoMo | 91.6 |
| LongMemEval | 93.4 |
| ~~BEAM 1M~~ | excluded — too expensive |

## Run mode: **overnight, outside Ralph**

Per-message extract is too slow (~3-5s per chunk × 419 chunks per
conversation × 10 conversations = 4-5 hrs for full LoCoMo) for
Ralph's 30-iteration cap. Running directly via nohup instead.

## Currently running

- **Full LoCoMo** (10 conversations, ~300 questions, 4-5 hrs, ~$5-15)
  - PID: 83676
  - Log: `/tmp/agentgc-locomo-overnight.log`
  - DBs: `/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.agentgc-bench-dbs/locomo_*_*.db`
  - Results: `/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/results/locomo/locomo_results_*.json`

## How to check tomorrow

```sh
# 1. Is it still running?
ps -p 83676 -o pid,etime,time,cmd

# 2. Latest progress (chunks ingested across all conversations)
tail -c 500 /tmp/agentgc-locomo-overnight.log | tr '\r' '\n' | tail -5

# 3. Total memories so far across all conversations
for db in /Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.agentgc-bench-dbs/locomo_*_*.db; do
    echo "$(basename $db): $(sqlite3 "$db" 'SELECT COUNT(*) FROM agentgc_memories')"
done

# 4. When done — final score table is at the bottom of the log
grep -A 8 -- "--- top_5 ---" /tmp/agentgc-locomo-overnight.log | tail -20

# 5. Or read the structured results JSON
ls -lat /Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/results/locomo/locomo_results_*.json | head -1
```

## Phase status snapshot

| Phase | Action | Status |
|---|---|---|
| P1 | Build green + smoke import | ✅ done |
| P2 | Adapter uses open_with_embedder + retrieve_hybrid | ✅ done in commit 81fe0ff |
| P3 | LoCoMo 3-Q smoke (rolled into P4) | 🟡 superseded by P4 overnight run |
| P4 | Full LoCoMo (10 conversations) | 🌙 RUNNING overnight (PID 83676) |
| P5 | Patch LongMemEval runner | ✅ done |
| P6 | LongMemEval 5-Q smoke | ⏳ pending — start after P4 lands |
| P7 | Full LongMemEval (500 Qs) | ⏳ pending |
| P8 | Final comparison table | ⏳ pending |

## Results

(append rows as P4 + P7 land)

| Run | Score | When |
|---|---|---|
| Mem0 LoCoMo (April 2026) | 91.6 | published |
| memgc — old extract + token-OR retrieve (3-Q smoke) | 2/3 (66.7%) | 2026-05-06 |
| **memgc — new extract + retrieve_hybrid (full LoCoMo)** | **TBD** | **running overnight 2026-05-07** |
| Mem0 LongMemEval (April 2026) | 93.4 | published |
| memgc — full LongMemEval | **TBD** | pending P4 result |
