# agentgc benchmark progress vs Mem0 (April 2026)

Tracking state for the Ralph benchmark loop. Read at start of every
iteration. Append a row when a phase completes.

## Targets (Mem0 April 2026)

| Benchmark | Mem0 score |
|---|---|
| LoCoMo | 91.6 |
| LongMemEval | 93.4 |
| ~~BEAM 1M~~ | excluded from this loop |

## Phase status

| Phase | Action | Status |
|---|---|---|
| P1 | Build green + smoke import | ✅ done (cargo build OK, both new methods callable) |
| P2 | Adapter uses open_with_embedder + retrieve_hybrid | ✅ done in commit 81fe0ff |
| P3 | LoCoMo 3-Q smoke ≥ 2/3 (regression gate) | 🟡 in progress |
| P4 | Full LoCoMo (10 conversations) | ⏳ pending |
| P5 | Patch LongMemEval runner for `--backend agentgc` | ✅ done in iteration 1 (memory-benchmarks repo) |
| P6 | LongMemEval 5-Q smoke | ⏳ pending |
| P7 | Full LongMemEval (500 Qs) | ⏳ pending |
| P8 | Final comparison table + DONE promise | ⏳ pending |

## Results

(append rows as phases complete)
