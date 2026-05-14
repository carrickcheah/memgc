# PRISM `answer()` workflow

How `mc.answer(question)` flows through the memgc pipeline — from user call to returned `Answer` dataclass.

This document reflects the architecture as of branch `feat/prism-prompt-fixes`
(2026-05-12), incorporating fixes #1–#31 + Option B (n_iter 3→2) + 4 perf
levers (early-exit, skip-verifier-on-unanimous, adaptive pool, n_iter cap).

---

## End-to-end flow

```
┌──────────────────────────────────────────────────────────────────────┐
│                  USER CALLS  mc.answer(question)                     │
└──────────────────────────────┬───────────────────────────────────────┘
                               │
                               ▼
                    ┌──────────────────────┐
                    │  1. ANALYZER         │  1 LLM call
                    │  prompts/analyzer.md │
                    │                      │
                    │  Decomposes question │
                    │  into sub-questions  │
                    │  + speakers          │
                    └──────────┬───────────┘
                               │
                               │  sub_qs = [
                               │    {text: "What did X do?", speakers: ["Gina"]},
                               │    {text: "Where did X go?", speakers: ["Jon"]},
                               │    ...
                               │  ]
                               ▼
        ┌──────────────────────────────────────────────────┐
        │  2. RECALL — build candidate pool                │
        │                                                  │
        │   ┌─────────────────────────┐                    │
        │   │  Extract entities       │ (Fix #4: style    │
        │   │  from question          │  vocab catches    │
        │   │  e.g. {Gina, Contemporary}│ "contemporary") │
        │   └──────────┬──────────────┘                    │
        │              │                                   │
        │              ▼                                   │
        │   ┌─────────────────────────┐                    │
        │   │  Entity-edge 1-hop      │ (Fix #4:          │
        │   │  expand                 │  entity_hops=1)   │
        │   │  Gina → Contemporary    │                    │
        │   └──────────┬──────────────┘                    │
        │              │                                   │
        │              ▼                                   │
        │   ┌─────────────────────────┐                    │
        │   │  bge-m3 embedder        │ Fix #8 (local)    │
        │   │  question → 1024-d vec  │                    │
        │   └──────────┬──────────────┘                    │
        │              │                                   │
        │              ▼                                   │
        │   ┌──────────────────────────────────────┐       │
        │   │  Storage.search_hybrid               │       │
        │   │                                      │       │
        │   │   ┌─────────────┐  ┌────────────┐    │       │
        │   │   │ sqlite-vec  │  │  FTS5      │    │       │
        │   │   │ vector KNN  │  │  BM25      │    │       │
        │   │   │ (top 100)   │  │  keyword   │    │       │
        │   │   └──────┬──────┘  └─────┬──────┘    │       │
        │   │          │ ┌──────────┐  │           │       │
        │   │          └►│   RRF    │◄─┘           │       │
        │   │            │  merge   │              │       │
        │   │            │  (k=60)  │              │       │
        │   │            └────┬─────┘              │       │
        │   │                 │                    │       │
        │   │                 ▼                    │       │
        │   │           Top-K hybrid               │       │
        │   │           candidates                 │       │
        │   └────────────────┬─────────────────────┘       │
        │                    │                             │
        │   For MAIN Q + each SUB-Q (Fix #31: k_pool=100)  │
        │   Dedup by memory_id                             │
        │   Cap at 300 candidates (Fix #31)                │
        │                    │                             │
        │                    ▼                             │
        │   ┌─────────────────────────────────────┐        │
        │   │  bge-reranker-v2-m3 (cross-encoder) │        │  Fix #7
        │   │  Score (query, memory) pairs        │        │  (local)
        │   │  Rerank, take top 150 (Fix #31)     │        │
        │   └──────────────┬──────────────────────┘        │
        │                  │                               │
        └──────────────────┼───────────────────────────────┘
                           │
                           │  pool = [Memory × up to 150]
                           │  self._mem_origin = {id: "main:...", "sub-Q:..."}  (Fix C)
                           ▼
        ┌──────────────────────────────────────────────────┐
        │  3. SELECTOR ↔ ADDER  loop (2 iterations, Opt B) │
        │                                                  │
        │  ┌──────────────────────────────────────────┐    │
        │  │ iter 1:                                  │    │
        │  │                                          │    │
        │  │   SELECTOR (prompts/selector.md)         │    │  LLM call
        │  │   "Maximize PRECISION. Default REMOVE.   │    │  per iter
        │  │    Modes: EVENT / DESCRIPTION /          │    │
        │  │    ATTRIBUTION (Fix #1) / DURATION /     │    │
        │  │    COMPARISON / TOPIC-ANCHORED"          │    │
        │  │           ↓                              │    │
        │  │   ADDER (prompts/adder.md)               │    │  LLM call
        │  │   "Recover BRIDGING facts.               │    │  per iter
        │  │    Be conservative.                      │    │
        │  │    Optional: emit probe→targeted recall" │    │
        │  └────────────────┬─────────────────────────┘    │
        │                   │                              │
        │                   ▼                              │
        │  ┌──────────────────────────────────────────┐    │
        │  │ iter 2: SELECTOR + ADDER (same)          │    │
        │  │ (Option B: hard-cap, was iter 3)         │    │
        │  │ Lever 1: early-exit if keep set stable   │    │
        │  └────────────────┬─────────────────────────┘    │
        │                   │                              │
        │   _force_include_intent (Fix #28) — bypass       │
        │   Selector for high-confidence intent matches:   │
        │     - DURATION: earliest decision anchor         │
        │     - COMPARE/both/in common: joint-speaker mems │
        │     - "what X said": memories with verbatim "..."│
        │                   │                              │
        │  Total: 2-4 LLM calls (1-2 selector + 1-2 adder) │
        │                   │                              │
        │   LIST evidence widening (Fix #25, Fix #30b):    │
        │   if question matches LIST-Q regex (martial      │
        │   arts / desserts / states / events / ...), top  │
        │   up evidence from ranked_pool up to 25 (Fix #31)│
        └───────────────────┼──────────────────────────────┘
                            │
                            │  evidence = [Memory × 5..25]
                            ▼
        ┌──────────────────────────────────────────────────┐
        │  4. GENERATOR  (N=7 parallel)                    │
        │     prompts/answer.md                            │
        │                                                  │
        │  Evidence rendered as tree-grouped buckets       │  Fix C
        │  by sub-Q (Fix C)                                │
        │                                                  │
        │  ┌──────────┐ ┌──────────┐ ┌──────────┐ ...     │  7 parallel
        │  │ sample 1 │ │ sample 2 │ │ sample 3 │  ...    │  LLM calls
        │  └────┬─────┘ └────┬─────┘ └────┬─────┘         │
        │       │            │            │                │
        │       └────────────┼────────────┘                │
        │                    │                             │
        │                    ▼                             │
        │  ┌─────────────────────────────────────────┐     │
        │  │  VOTE (Jaccard cluster, ≥0.5 overlap)   │     │
        │  │  Tie-break: cluster size + token count  │     │
        │  │  Winner: longest in winning cluster     │     │
        │  └────────────────┬────────────────────────┘     │
        └───────────────────┼──────────────────────────────┘
                            │
                            │  answer = "..."  (best of 7)
                            ▼
        ┌──────────────────────────────────────────────────┐
        │  5. VERIFIER                                     │  1 LLM call
        │     prompts/verifier.md                          │  (Lever 2:
        │                                                  │   SKIPPED if
        │  Check 8+ failure modes:                         │   Generator
        │    1. TRUNCATED                                  │   vote was
        │    2. FORMAT MISMATCH                            │   unanimous
        │    3. DATE MATH ERROR                            │   7/7)
        │    4. WRONG EVIDENCE                             │
        │    5. ABSTRACT THEME (strict — Fix #21b)         │
        │    6. RELATIVE_TIME_LEAK     (Fix #6a)           │
        │    7. OVER_SPECIFIED_DATE    (Fix #6a)           │
        │    8. PARAPHRASE_BLOAT       (Fix #6a)           │
        │    9. LIST-TRUNCATION        (Fix #21b)          │
        │                                                  │
        │  Return PASS or REGENERATE(fix_hint)             │
        └────────────────┬─────────────────────────────────┘
                         │
                         │ ┌─ PASS ───────────────────────────────┐
                         │ │                                      │
                         │ │   ◄── Verifier said good!            │
                         │ │                                      │
                         │ └──────────────────────────────────────┘
                         │
                         │ ┌─ REGENERATE ─────────────────────────┐
                         │ │                                      │
                         │ │   Generator runs ONE more time       │  +1 LLM call
                         │ │   with fix_hint as feedback          │  (on retry)
                         │ │                                      │
                         │ └───────────────┬──────────────────────┘
                         │                 │
                         └─────────────────┘
                         │
                         ▼
            ┌──────────────────────────┐
            │  RETURN Answer(          │
            │    text=...,             │
            │    memories=[evidence],  │
            │    elapsed_s=...,        │
            │    tokens={...}          │
            │  )                       │
            └──────────────────────────┘
```

---

## LLM call budget per question

| Stage | LLM calls | Notes |
|---|---|---|
| Analyzer | 1 | decompose question |
| Recall | 0 | vec + BM25 + rerank only — embedder is local, not LLM |
| Selector ⇔ Adder | 2-4 | Option B: 2 iters max; Lever 1 early-exits if stable after iter 1 |
| Generator | 7 | N=7 self-consistency |
| Verifier | 0-1 | Lever 2: SKIPPED on unanimous Generator vote |
| Regenerate | +1 (opt) | only if verifier flags |
| **Total per Q** | **10-13 (+1)** | down from 15 in v0.3 |

---

## Where each fix lives in the pipeline

| Pipeline stage | Fixes applied |
|---|---|
| Extract (write side) | #3 (date + quote), #6b (atomicity rule), #13 (vague-time exception), #16 (4 rules: expanded quote, joint subject, specific noun, photo-event), #20 (INTENT NORMALIZATION canonical decision verbs), #21a (savor / Hoodies strengthen) |
| Storage | #8 (bge-m3 → 1024-d `vec_memory`), #23 (entity-filter widening — decision-anchor preservation) |
| Recall | #31 (`k_pool=100`, `_POOL_CAP_MIN=300`), #4 (style entities + `entity_hops=1`), #7 (bge-reranker-v2-m3), Lever 3 (adaptive pool size: halved when ≤1 sub-Q) |
| Analyzer | #14 ("what makes X a Y" pattern), #15 (how-long, advice-about-Z, compare, promote-synonyms), Option C Wave 2 (Q04/Q06/Q25 patterns) |
| Selector + Adder | #1 (ATTRIBUTION/COMPARISON mode), #10 (topic-anchored ATTRIBUTION), #15 (Adder synonym probes), Option B (n_iter 3→2), Lever 1 (early-exit on stable keep), Option C Wave 1 (Q27/Q32/Q57/Q75 rules) |
| Force-include intent (post-Selector) | #28 (DURATION earliest-decision + COMPARE-AS-JOINT — widened to include `both`/`in common` — + VERBATIM-PHRASE quoted-memory injection) |
| Evidence widening | #25 → #31 (LIST-Q regex: `what (events / martial arts / exercises / desserts / states / activities / people / damages / areas / ...)`; cap 7 → 10 → 25) |
| Generator | #2 (priority + list-floor + EXACT-WORDS), #5 (in-text date), Fix C (tree-grouped evidence), #9 (specificity-weighted vote), #12 (NAME / VERB / SAY-ABOUT-TOPIC dispatch), #19 (vague-time pass-through), #26 (earliest-anchor rule for "how long") |
| Verifier | #6a (RELATIVE_TIME_LEAK + OVER_SPECIFIED_DATE + PARAPHRASE_BLOAT), #11 (conservativeness + evidence-binding + cite_memory_id guard), #21b (strict ABSTRACT_THEME + LIST_TRUNCATION), Lever 2 (skip on unanimous Generator vote) |
| Reverted | #29 (PREFER tag) — regressed single-hop by overriding majority vote |

---

## Key data structures

| Variable | Type | What it holds |
|---|---|---|
| `question` | `str` | The user's natural-language question |
| `sub_qs` | `list[dict]` | Analyzer output: `[{text, speakers}]` |
| `pool` | `list[Memory]` | Reranked candidate memories (after main + sub-Q recall + dedup + rerank — up to 150 after Fix #31) |
| `self._mem_origin` | `dict[str, str]` | Maps `memory.id` → origin label (`"main: ..."` or `"sub-Q: ..."` or `"probe: ..."`) — used by tree-grouped evidence (Fix C) |
| `selected` | `list[str]` | Memory IDs kept by Selector/Adder loop |
| `evidence` | `list[Memory]` | Final memories passed to Generator (5–25 rows after Fix #31 LIST widening) |
| `candidates` | `list[str]` | N=7 generated answer strings |
| `verdict` | `dict` | `{"verdict": "PASS"\|"REGENERATE", "fix_hint": "..."}` |
| return | `Answer` | `text, memories, elapsed_s, tokens` |

---

## Files

| File | Role |
|---|---|
| `src/memgc/memgc.py` | Public `MemGC` class + `answer()` entry point + lazy-loaders |
| `src/memgc/agent/prism.py` | `PrismAgent` — the full loop above |
| `src/memgc/prompts/analyzer.md` | step 1 |
| `src/memgc/prompts/selector.md` | step 3 (Selector) |
| `src/memgc/prompts/adder.md` | step 3 (Adder) |
| `src/memgc/prompts/answer.md` | step 4 |
| `src/memgc/prompts/verifier.md` | step 5 |
| `src/memgc/embedding/bge.py` | local bge-m3 (Fix #8) |
| `src/memgc/rerank.py` | bge-reranker-v2-m3 (Fix #7) |
| `src/memgc/storage.py` | sqlite-vec + FTS5 + entity graph |
| `src/memgc/extract.py` | write-side: facts → DB |

---

## Performance asymmetry

- **Analyzer + Recall** handle ONE question and produce a FLAT pool. Recall is
  embedder + SQL, no LLM cost. Multiple sub-Q recall calls run sequentially (~250ms total).
- **Selector ⇔ Adder** LOOPS over the pool 2× (Option B) — was the LATENCY
  bottleneck at 3 iters / ~30s; now ~12-15s with Lever 1 early-exit.
- **Generator** FANS OUT to 7 parallel samples, then a single vote collapses
  them — this is the TOKEN bottleneck (~30K input shared + 7 × ~500 output ≈ 33K total).
- **Verifier** is the final gate — 0-1 calls; Lever 2 skips when the Generator's
  7 samples are unanimous (saves ~6s + ~5K tokens on the cheap-clear cases).

Total wall time per Q on Azure GPT-5.5 + local bge models: **~50-90s** (was
~80-120s before Option B + 4 levers). Per-Q tokens: **~55-65K input / ~4-5K output**
≈ **$0.05/Q**.

---

## When the pipeline currently fails

### Conv-1 (Jon & Gina, 81 scored Qs) — final after Fix #1–#28

**70/81 (86.4%) — last stable baseline.** Remaining 11 wrongs split:

- **multi-hop (3 wrong):** mostly require deeper extract-side inference.
- **temporal (1 wrong):** edge-case "between X and Y" math.
- **single-hop (7 wrong):** verbatim-phrase recall on specific quotes,
  abstract-theme miscalls that Fix #21b's stricter Verifier could not
  catch without false positives on Q01.

Fix #29 (PREFER tag) was attempted and reverted (regressed single-hop −3).

### Conv-2 (John & Maria, 144 scored Qs) — first 45 sampled

**27/45 (60%) — exposed two new failure modes**:

- **List-truncation / list-substitution (12 of 18 wrong):** Generator
  returns 1 of N items when gold is a 2-5 item list (`Kickboxing,
  Taekwondo` → `taekwondo`; `David, Jean, Cindy, Laura` → `Jean, kids,
  others`). Cause: Selector's lexical bias drops category-member memories;
  N=7 Generator vote collapses to the most-salient single item.
- **Relative-date format (3 of 18 wrong):** gold uses "The [week/Sunday]
  before [next session date]" — our Generator outputs absolute dates and
  the judge sometimes rejects.
- **Wrong recall / false abstain (3 of 18 wrong):** gold memory missed
  by extract or buried beyond rerank top-150.

Fix #31 (Option 1 brute-force: pool 40→100, evidence 10→25, rerank
80→150) is the current experiment. Early data (Q1-9): **2/9 vs baseline
0/9**. Partial wins: `kickboxing` now reaches evidence; `Pacific
Northwest` now in pred; `peach cobbler` recovered. Remaining: Selector
still drops the *second* item of 2-item gold lists.

### Failure stage breakdown (conv-1 + conv-2 combined, current)

| Stage | Failure mode | Count |
|---|---|---|
| Extract | gold-anchor memory not created | ~5 |
| Recall + Rerank | gold buried below rerank top-150 | ~2 |
| Selector | drops 2nd-of-N category items even when present | ~10 |
| Generator/Vote | majority vote collapses N-item list to 1 | ~8 |
| Verifier | false-positive abstract-theme | ~1 |
| Judge | relative-date format mismatch | ~3 |

Detailed conv-2 triage: [`docs/logs/conv2-partial-2026-05-12-triage.md`](../logs/conv2-partial-2026-05-12-triage.md).
