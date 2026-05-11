# PRISM `answer()` workflow

How `mc.answer(question)` flows through the memgc pipeline — from user call to returned `Answer` dataclass.

This document reflects the architecture as of branch `feat/prism-prompt-fixes`
(2026-05-11), incorporating fixes #1–#8 + B + C + #6a + #6b.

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
        │   │   │ (top 40)    │  │  keyword   │    │       │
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
        │   For MAIN Q + each SUB-Q (Fix B: k_pool=40)     │
        │   Dedup by memory_id                             │
        │   Cap at 120 candidates                          │
        │                    │                             │
        │                    ▼                             │
        │   ┌─────────────────────────────────────┐        │
        │   │  bge-reranker-v2-m3 (cross-encoder) │        │  Fix #7
        │   │  Score (query, memory) pairs        │        │  (local)
        │   │  Rerank, take top 80                │        │
        │   └──────────────┬──────────────────────┘        │
        │                  │                               │
        └──────────────────┼───────────────────────────────┘
                           │
                           │  pool = [Memory × 80]
                           │  self._mem_origin = {id: "main:...", "sub-Q:..."}  (Fix C)
                           ▼
        ┌──────────────────────────────────────────────────┐
        │  3. SELECTOR ↔ ADDER  loop (3 iterations)        │
        │                                                  │
        │  ┌──────────────────────────────────────────┐    │
        │  │ iter 1:                                  │    │
        │  │                                          │    │
        │  │   SELECTOR (prompts/selector.md)         │    │  LLM call
        │  │   "Maximize PRECISION. Default REMOVE.   │    │  per iter
        │  │    Modes: EVENT / DESCRIPTION /          │    │
        │  │    ATTRIBUTION (Fix #1)"                 │    │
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
        │  └──────────────────────────────────────────┘    │
        │                   │                              │
        │                   ▼                              │
        │  ┌──────────────────────────────────────────┐    │
        │  │ iter 3: SELECTOR + ADDER (same)          │    │
        │  │ (final iter — probe disabled)            │    │
        │  └────────────────┬─────────────────────────┘    │
        │                   │                              │
        │  Total: 6 LLM calls (3 selector + 3 adder)       │
        │                   │                              │
        │   Evidence floor: if Selector pruned <5,         │
        │   top up from reranker-ranked pool               │
        └───────────────────┼──────────────────────────────┘
                            │
                            │  evidence = [Memory × 5..15]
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
        │     prompts/verifier.md                          │
        │                                                  │
        │  Check 8 failure modes:                          │
        │    1. TRUNCATED                                  │
        │    2. FORMAT MISMATCH                            │
        │    3. DATE MATH ERROR                            │
        │    4. WRONG EVIDENCE                             │
        │    5. ABSTRACT THEME                             │
        │    6. RELATIVE_TIME_LEAK     (Fix #6a)           │
        │    7. OVER_SPECIFIED_DATE    (Fix #6a)           │
        │    8. PARAPHRASE_BLOAT       (Fix #6a)           │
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
| Recall | 0 | vec + BM25 + rerank only |
| Selector ⇔ Adder | 6 | 3 iters × 2 calls |
| Generator | 7 | N=7 self-consistency |
| Verifier | 1 | pass/regen judgment |
| Regenerate | +1 (opt) | only if verifier flags |
| **Total per Q** | **15 (+1)** | |

---

## Where each fix lives in the pipeline

| Pipeline stage | Fixes applied |
|---|---|
| Extract (write side) | #3 (date + quote), #6b (atomicity rule), #13 (vague-time exception), #16 (4 rules: expanded quote, joint subject, specific noun, photo-event) |
| Storage | #8 (bge-m3 → 1024-d `vec_memory`) |
| Recall | Fix B (`k_pool=40`), #4 (style entities + `entity_hops=1`), #7 (bge-reranker-v2-m3) |
| Analyzer | #14 ("what makes X a Y" pattern), #15 (how-long, advice-about-Z, compare, promote-synonyms patterns) |
| Selector + Adder | #1 (ATTRIBUTION/COMPARISON mode), #10 (topic-anchored ATTRIBUTION), #15 (Adder synonym probes) |
| Generator | #2 (priority + list-floor + EXACT-WORDS), #5 (in-text date), Fix C (tree-grouped evidence), #9 (specificity-weighted vote), #12 (NAME / VERB / SAY-ABOUT-TOPIC dispatch) |
| Verifier | #6a (RELATIVE_TIME_LEAK + OVER_SPECIFIED_DATE + PARAPHRASE_BLOAT), #11 (conservativeness + evidence-binding + cite_memory_id guard) |

---

## Key data structures

| Variable | Type | What it holds |
|---|---|---|
| `question` | `str` | The user's natural-language question |
| `sub_qs` | `list[dict]` | Analyzer output: `[{text, speakers}]` |
| `pool` | `list[Memory]` | Reranked candidate memories (after main + sub-Q recall + dedup + rerank) |
| `self._mem_origin` | `dict[str, str]` | Maps `memory.id` → origin label (`"main: ..."` or `"sub-Q: ..."` or `"probe: ..."`) — used by tree-grouped evidence (Fix C) |
| `selected` | `list[str]` | Memory IDs kept by Selector/Adder loop |
| `evidence` | `list[Memory]` | Final memories passed to Generator (5–15 rows) |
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

- **Analyzer + Recall** handle ONE question and produce a FLAT pool.
- **Selector ⇔ Adder** LOOPS over the pool 3× refining selection — this is the LATENCY bottleneck (~30s wall sequential).
- **Generator** FANS OUT to 7 parallel samples, then a single vote collapses them — this is the TOKEN bottleneck (~30K input shared + 7 × ~500 output ≈ 33K total).
- **Verifier** is the final gate — 1 call safety net that can trigger ONE retry.

Total wall time per Q on Azure GPT-5.5 + local bge models: ~50-100s.
Token cost: ~52K input / ~5K output per Q ≈ $0.05 / Q.

---

## When the pipeline currently fails

From the 2026-05-11 bench analysis (16 wrong of 79 Qs answered):

- **2 of 16** failures trace to Recall (right memory never retrieved). Pool quality is now strong.
- **3 of 16** trace to Selector (right memory kept but lost in pruning).
- **6 of 16** trace to Generator/Vote (right evidence, wrong answer chosen).
- **2 of 16** trace to Verifier (turned correct → wrong via bad regen).
- **5 of 16** trace to Extract (gold-anchor memory was never created — needs inference or joint subjects).

Detailed analysis: [`docs/issues/2026-05-11-wrong-q-deep-analysis.md`](../issues/2026-05-11-wrong-q-deep-analysis.md).

### Update (2026-05-11 — after Fix #9–#16)

Focused 16-Q re-bench: **9/16 wrongs recovered (56.2%)**.

Pipeline-stage status after the new fixes:

- **Extract** — strengthened with Fix #13, #16 (4 new rules); re-ingest required for Fix #16 to apply.
- **Selector/Adder** — topic-anchored (Fix #10) + synonym probes (Fix #15).
- **Generator** — question-type dispatch (Fix #12) + specificity vote (Fix #9).
- **Verifier** — conservativeness + evidence-binding (Fix #11) actively prevents hallucinated regens.
- **Analyzer** — expanded patterns (Fix #14, #15) cover more question shapes.
