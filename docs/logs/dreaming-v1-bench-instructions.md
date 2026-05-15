# dreaming() v1.0 Bench Gate — Run Instructions

**Status:** Ready to run. v1.0 code is complete on branch `worktree-dream-v1`
with 168 tests green, ruff clean, mypy clean.

**Spec:** `docs/superpowers/specs/2026-05-16-agentic-dreaming-design.md`
**Plan:** `docs/superpowers/plans/2026-05-16-agentic-dreaming-plan.md`
**This file:** captures the bench gate (Task 18) that must pass before
merging v1.0 to main.

---

## Pre-flight

```sh
cd /Users/carrickcheah/Project/root_ai/memgc/.claude/worktrees/dream-v1/memgc-py
# .env is already symlinked to the main repo's .env
uv run pytest -q        # should be 168/168 green
git log --oneline | head -20   # 18 v1 commits on top of df89326 (main)
```

If any of those fail, the bench is not gated — investigate first.

---

## Bench run command

The bench harness already has `--dreaming-bench` from prior work. The
v1.0 dreaming() runs inside the bench's mid-flow position (after ingest,
before answer):

```sh
DATE=$(date -u +%Y-%m-%d)
LOG="/Users/carrickcheah/Project/root_ai/memgc/docs/logs/dreaming-v1-${DATE}-locomo81.log"

uv run python examples/locomo_conv1.py \
    --skip-ingest \
    --dreaming-bench \
    > "$LOG" 2>&1 &
```

Live monitor (per CLAUDE.md hard rule):

```sh
tail -f /Users/carrickcheah/Project/root_ai/memgc/docs/logs/dreaming-v1-2026-05-16-locomo81.log
```

(Substitute today's date in the file name.)

**Note:** `--skip-ingest` assumes you have a pre-ingested LoCoMo DB. If
not, drop the flag — first run will ingest (~10 min on Azure GPT-5.5)
then bench.

Expected wall time: **~70 minutes** for the full 81-Q sweep on Azure
GPT-5.5 + DeepSeek + bge-m3 + bge-reranker-v2-m3.

---

## Gate criteria — all 4 must pass to merge

### Gate 1: Overall answer-quality delta vs no-dreaming baseline

- **Baseline:** 60/81 (74.1%) — the no-dreaming reference from prior runs
- **v1.0 result:** must be **≥ 58/81** (delta ≥ −2 points)
- **Why:** the bench's run-to-run noise floor is ~2 points; we must not
  regress beyond noise

### Gate 2: Default-gate archives a meaningful fraction

- v1.0 must archive **≥ 30 / 1000 cold rows** at default `PromotionGates()`
  (0.10 / 1 / 1)
- **Why:** Proves Gap A is fixed — the library no longer no-ops at default.
  v0.4.0 archived 0 rows at default; that's the bug we're closing.

### Gate 3: Per-Q latency increase modest

- v1.0 per-Q latency ≤ **+20%** vs no-dreaming baseline
- **Why:** dreaming itself is one-shot (~5-15s, run once before all 81
  answers); per-Q answer latency should be similar to no-dreaming since
  the answer pipeline is unchanged.

### Gate 4: No category drops more than 5 points

- multi-hop, single-hop, temporal — each must be within −5 points of
  baseline
- **Why:** an overall delta of −2 might hide a category-specific collapse
  (e.g., temporal Qs particularly hurt by archives of date-bearing memories)

---

## What the bench output looks like

Mirror Mem0's reporting (per CLAUDE.md hard rule):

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

Plus the dream summary line in the log:

```
[bench] running pre-dream → /tmp/<dreamed-db-path>
[dream] light.0 (0.04s): copied source → ...
[dream] light.1 (0.13s): loaded N memories
[dream] light.2 (0.05s): scored: HOT=N BORDER=N COLD=N
[dream] rem.3 (0.21s): clustered into K groups
[dream] rem.5 (4.2s): mined N insights
[dream] deep.4 (3.8s): judged K clusters
[dream] deep.6 (0.18s): committed: archived=N promoted=N merged=N
[bench] dream done: Dream completed: scanned=N archived=N elapsed=...s
```

---

## Per-Q breakdown (also required, per CLAUDE.md hard rule)

After the bench completes, generate the per-Q step breakdown table at:

```
docs/logs/dreaming-v1-<DATE>-locomo81-breakdown.md
```

The breakdown should parse the verbose log and produce one block per Q:

```
Q01 breakdown
Step                Where             Time     % of total
─────────────────────────────────────────────────────────
Analyzer            DeepSeek cloud    Xs       XX%
Recall (Step 2)     Pure code         Xs       XX%
Selector iter 1     DeepSeek cloud    Xs       XX%
Adder iter 1        DeepSeek cloud    Xs       XX%
...
Generator (N=7)     DeepSeek cloud    Xs       XX%
Verifier            DeepSeek/SKIP     Xs       XX%
                                      ─────
                                      XXXs
```

(Plus separately the one-shot dream cost at the top of the breakdown.)

---

## Decision matrix after the bench

| Outcome | Action |
|---|---|
| All 4 gates pass | Merge `worktree-dream-v1` to `main`, tag `v1.0.0a1`, push |
| Gate 1 fails by ≥3 points | Investigate score weights or LLM Judge prompt; re-bench |
| Gate 2 fails (archives < 30) | PromotionGates defaults too conservative; lower `min_score` to 0.075 and re-bench |
| Gate 3 fails (latency +20-50%) | Cluster count too high; investigate Phase 3 parameters |
| Gate 4 fails (any category > 5pt drop) | Investigate which memory kind is being wrongly archived; may need `instructions=` tuning or coverage-budget addition |

If multiple gates fail, **do not merge**. Re-tune in a follow-up commit
on `worktree-dream-v1` and re-run the bench.

---

## Implementation status — for the merge gate

| Task | Commit | Tests | Notes |
|---|---|---|---|
| 1. Schema migration | `e54939c`, `71b48e3` (fix) | +5 | new tables + Memory.kind/promoted_at/importance |
| 2. clone_to_path | `f537d9b` | +2 | SQLite BACKUP API |
| 3. extract version bump | `76fb853` | +2 | closes Gap B |
| 4. session persistence | `f48af24` | +4 | enables Phase 5 |
| 5. memory_recall_log | `157577a` | +3 | enables relevance + diversity |
| 6. dream/types.py | `7928f3a` | +7 | Dream / DreamStats / PromotionGates |
| 7. dream/score.py | `91ddaa7` | +13 | 6-component + Gap A closed |
| 8. Storage helpers | `372801c` | +10 | Phase 1/6 helpers |
| 9. dream/cluster.py | `92f5b27` | +8 | union-find |
| 10. dream/judge.py | `26ec24b` | +10 | LLM Judge KEEP/ARCHIVE/MERGE/PRUNE |
| 11. dream/insight.py | `5501321` | +7 | session-mined facts |
| 12. dream/diary.py | `ef3cbd2` | +5 | markdown narrative |
| 13+14. orchestrator + cleanup | `b72def0` | -22 +3 | wires all 6 phases; old v0.4 removed |
| 15. mc.explain() | `7f9f653` | +5 | per-memory introspection |
| 16. mc.health() | `65c3607` | +6 | DB health probe |
| 17. exports + version bump | `b10bfd7` | 0 | 1.0.0a1, CHANGELOG |
| 18. bench gate | (this file) | — | run-and-verify |

**Total: 17 code commits + 1 final bench artifact. 168 tests green.**
Baseline before v1 work: 100 tests. Net +68 tests (added 87, removed 19 v0.4).

---

## Generated 2026-05-16 by the v1.0 implementation pipeline.
