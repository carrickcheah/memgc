# PRISM `answer()` flow

How `mc.answer(question)` flows through PRISM, step by step.

## Index

- [Step 1. Analyzer ( LLM = 1 )](#step-1-analyzer--llm--1-) — split question into sub-Qs
- [Step 2. Recall ( LLM = 0 )](#step-2-recall--llm--0-) — entity filter → vec + BM25 → rerank
  - [2.1 Extract entities from question](#21-extract-entities-from-question)
  - [2.2 Look up DB entity IDs](#22-look-up-db-entity-ids)
  - [2.3 Entity filter (SQL pre-narrow)](#23-entity-filter-sql-pre-narrow)
  - [2.4 Vec + BM25 fusion](#24-vec--bm25-fusion)
  - [2.5 Multi-recall + dedup](#25-multi-recall--dedup)
  - [2.6 Reranker](#26-reranker)
- [Step 3. Selector ⇔ Adder ( LLM = 2-4 )](#step-3-selector--adder--llm--2-4-) — pick the 5-25 memories
- [Interlude: what is "evidence"?](#interlude-what-is-evidence) — the 5-25 memories handed to Generator
- [Step 4. Generator ( LLM = 7 )](#step-4-generator--llm--7-) — N=7 self-consistency vote
- [Step 5. Verifier ( LLM = 0-1 )](#step-5-verifier--llm--0-1-) — pass / regenerate

**Total LLM calls per question: 10-13** (+1 on regenerate).

---

## Prompt-to-step mapping

All prompts live in `memgc-py/src/memgc/prompts/`. The 5 steps in `answer()` use these:

| Step | Prompt file | Used by |
|---|---|---|
| Step 1. Analyzer | `analyzer.md` | LLM, splits question into sub-Qs |
| Step 2. Recall | — | No prompt. Pure code + bge-m3 embedder + bge-reranker |
| Step 3. Selector ⇔ Adder | `selector.md` + `adder.md` | LLM, picks 5-25 memories from pool |
| Step 4. Generator | `answer.md` | LLM, writes the answer from evidence |
| Step 5. Verifier | `verifier.md` | LLM, checks the final answer |

**Other prompts (not used by `answer()`):**

| Prompt file | Used by | Purpose |
|---|---|---|
| `extract.md` | `mc.extract(messages)` | Turn conversation into atomic memory facts |
| `consolidate.md` | `mc.consolidate(messages)` | Compress messages into YAML AgentState snapshot |
| `rerank.md` | optional `LlmReranker` | LLM fallback when bge-reranker isn't installed |

---

## Step 1. Analyzer ( LLM = 1 )

The Analyzer LLM is the first step in PRISM. It reads the user's question once and decides:

1. How many sub-questions to split it into (1-5 typically)
2. What each sub-question is (the actual text)
3. Which speaker each sub-Q should focus on
4. What date range (if any) to filter by

Output is JSON:
```json
{
  "sub_questions": [
    {"text": "Where did Maria move?", "speakers": ["Maria"], "date_range": null},
    {"text": "Where has Maria traveled?", "speakers": ["Maria"], "date_range": null},
    {"text": "Where did Maria study?", "speakers": ["Maria"], "date_range": null}
  ]
}
```

**Cost:** 1 LLM call. ~4-10s.

---

## Step 2. Recall ( LLM = 0 )

Build the candidate pool. NOT an LLM call — pure retrieval (embedder + SQL + reranker). Runs **once per question + once per sub-question**, results merged and deduped.

### 2.1 Extract entities from question

Runs the `entity.extract_entities()` regex extractor on the question text. Pure code (no LLM, no embeddings) — `src/memgc/entity.py`, ~150 lines.

**What qualifies as an entity (5 types):**

| Type | Example | Rule |
|---|---|---|
| Capitalized name (person) | `Maria`, `John` | Single capitalized word, not on deny list |
| Capitalized multi-word (place/org) | `New York`, `Marley Flooring`, `DoorDash` | Capitalized run, 1-4 tokens |
| Quoted text (thing) | `"Let's live it up"` | Single/double/curly quotes, 2-80 chars |
| Lowercase noun compound (thing) | `online clothing store`, `dance competition` | 2-3 lowercase words ending in a known head (`store`, `studio`, `competition`, `festival`, ~60 heads) |
| Style terms (thing) | `contemporary`, `ballet`, `jazz`, `vintage` | Single lowercase word in the style-terms allowlist (~40 dance/music/fashion words, Fix #4) |

**REJECTED (never entities):**
- Generic capitalized words: `Yes`, `No`, `Monday`, `Today`, `Hello`
- Pronouns: `They`, `We`, `I`, `She`, `Both`
- Modals / aux verbs: `Has`, `Will`, `Could`, `Was`
- Generic nouns: `thing`, `stuff`, `way`, `time`, `place`

**Example:** `"What activities has Maria done with her church friends?"`
- `Maria` → kept (capitalized name)
- `activities` / `church` / `friends` → dropped (lowercase, not a noun-compound head, not on style allowlist)
- `has` / `with` / `her` → dropped (stopwords / pronouns)

**Output:** `[("Maria", "person")]`

Cost: pure regex, ~1ms.

### 2.2 Look up DB entity IDs

For each extracted name, query the `entity` table to find matching `entity_id`s.

```sql
SELECT id FROM entity WHERE name IN ('Maria', 'church');
```

`"Maria"` may resolve to **multiple IDs** if extract created variants (e.g., "Maria", "Maria S.", "Mar").

**Trace line example:** `entity filter: 7 ids from 1 question entities`
- `1 question entity` = step 2.1 output (just `Maria`; `church` filtered as low-value)
- `7 ids` = step 2.2 output (Maria resolved to 7 entity rows)

Cost: 1 SQL query, ~5ms.

### 2.3 Entity filter (SQL pre-narrow)

Use those entity IDs as a `WHERE` clause to narrow the candidate memory pool **before** vec/BM25 search runs.

```sql
SELECT memory_id FROM memory_entity WHERE entity_id IN (7 ids)
```

Only memories tagged with at least one of the entity IDs survive. Drops the search universe from ~all memories to typically ~hundreds.

Cost: 1 SQL query, ~10ms.

### 2.4 Vec + BM25 fusion

Two parallel searches over the entity-filtered set, results merged.

| Type | Method |
|---|---|
| **BM25** | Keyword search — match literal words |
| **Vec KNN** | Embedding search — match meaning (synonyms, paraphrases) |
| **RRF** | Combine both lists into one ranked result |

**So step 2.4 = keyword search + embedding search, then merged.**

Details:
- **Vec KNN** — `sqlite-vec` on the 1024-d `bge-m3` embedding of the question. Top 100.
- **BM25** — `FTS5` keyword search. Top 100.
- **RRF (Reciprocal Rank Fusion, k=60)** — merges the two top-100 lists. Formula:
  ```
  score(memory) = 1/(60 + vec_rank)  +  1/(60 + bm25_rank)
  ```
  Memories ranking high in *either* list survive; appearing in BOTH lists gives a boost.

**Why both?** Pure vec misses exact-keyword matches when the embedder is weak; pure BM25 misses synonyms (the "martial arts → kickboxing" problem). Together they cover each other's blind spots.

Cost: 2 SQL queries (~10ms each) + 1 embedder call (`bge-m3` local, ~50ms). Zero LLM cost.

### 2.5 Multi-recall + dedup

**Multi-recall = repeat steps 2.1–2.4 once per question (main + each sub-Q).**
**Dedup = remove duplicate memories that show up in multiple recall calls.**

Concrete example for `"What activities has Maria done with her church friends?"`:

```
Analyzer produced 4 sub-Qs.
So recall runs 5 times total: main Q + 4 sub-Qs.

  Main Q:     "What activities..."       → top 100 memories
  Sub-Q 1:    "Where did Maria travel..." → top 100 memories
  Sub-Q 2:    "What did Maria perform..." → top 100 memories
  Sub-Q 3:    "What did Maria study..."   → top 100 memories
  Sub-Q 4:    "What store did Maria go..."→ top 100 memories
                                            ───
                                            500 raw memories total
```

Most sub-Qs find **overlapping** memories (Maria's hiking memory shows up in main, sub-Q 1, sub-Q 2, etc.). Dedup keeps each memory **once** even if it appeared in 5 lists.

After dedup: typically **~150 unique memories**. Cap at **300** (Fix #31) just in case.

**Why repeat instead of one big search?** Each sub-Q is a *different angle* on the same question. Sub-Q 1 (`"Where did Maria travel"`) finds travel memories the main Q might rank lower. Sub-Q 4 (`"What store"`) finds shopping memories. Running them separately gives each angle its own top-100 → no facet is missed.

Cost: each recall call ≈ ~70ms (embedder + 2 SQL). 5 recall calls ≈ ~350ms total. Still **no LLM**.

### 2.6 Reranker

The `bge-reranker-v2-m3` cross-encoder scores every (question, memory) pair and sorts the pool best→worst. Keeps top **150** (Fix #31).

**The full funnel — worked example with 1000 raw memories:**

```
recall produces 1000 raw memories
        ↓
2.5 dedup removes duplicates → say 700 unique
        ↓
2.5 cap drops worst 400 → keeps top 300
        ↓
2.6 reranker scores all 300, sorts best→worst
        ↓
2.6 keeps top 150 (best by reranker score)
        ↓
Selector reads 150 (already sorted)
```

So: **1000 → 700 (dedup) → 300 (cap) → 150 (reranker keeps + sorts).** The Selector then picks 5-25 from those 150.

**Trace line examples:**
- `reranker (1.2s): top-150 of 150` — input was 150, pure reorder
- `reranker (1.6s): top-150 of 280` — input was 280, dropped worst 130

Cost: 1 reranker call, ~200-500ms (local model). NOT an LLM.

---

## Step 3. Selector ⇔ Adder ( LLM = 2-4 )

LLM loop that picks **5-25 memories** from the 150-memory pool.

- **Selector** = the cutter. Aggressive — defaults to REMOVE. Picks ~5 most relevant.
- **Adder** = the safety net. Conservative — defaults to KEEP. Rescues memories Selector dropped + can emit a probe.

### The full flow

```
┌──────────────────────────────────────────────────────────┐
│  Pool from Step 2.6: 150 memories (already sorted)       │
└─────────────────────────┬────────────────────────────────┘
                          │
                          ▼
                   ╔══════════════╗
                   ║   ROUND 1    ║
                   ╚══════╤═══════╝
                          │
            ┌─────────────▼─────────────┐
            │ SELECTOR (LLM)            │
            │ reads all 150 snippets    │
            │ picks 5 most relevant     │
            │ output: keep = [a,b,c,d,e]│
            └─────────────┬─────────────┘
                          │
                          │ kept_so_far = {a, b, c, d, e}
                          ▼
            ┌───────────────────────────┐
            │ ADDER (LLM)               │
            │ reads same 150 + sees     │
            │ what Selector kept        │
            │ checks: "Did Selector     │
            │ drop anything important?" │
            │ output: keep = [a,b,c,d,e,│
            │                  f]   ←──┐│
            │ AND optionally probe:     ││
            │   "Maria store church"────┼┼─→ triggers NEW recall
            │                           ││    adds ~3 new mems
            └─────────────┬─────────────┘│    to pool (now 153)
                          │              │
                          │ kept_so_far = {a, b, c, d, e, f}
                          │
                          │ Lever 1: did keep_so_far change?
                          │   NO  → early exit (skip Round 2)
                          │   YES → continue to Round 2
                          │
                          ▼
                   ╔══════════════╗
                   ║   ROUND 2    ║
                   ╚══════╤═══════╝
                          │
            ┌─────────────▼─────────────┐
            │ SELECTOR (LLM)            │
            │ reads pool again (150 or  │
            │ 153 if probe ran), sees   │
            │ Round-1 keep set as hint  │
            │ picks 5-8                 │
            └─────────────┬─────────────┘
                          │
                          ▼
            ┌───────────────────────────┐
            │ ADDER (LLM)               │
            │ final rescue pass         │
            └─────────────┬─────────────┘
                          │
                          │ kept = 5-8 memories
                          ▼
            ┌───────────────────────────┐
            │ FORCE-INCLUDE (Fix #28)   │  NOT an LLM — pure code
            │ - Duration Q? → inject    │
            │   earliest "decided" mem  │
            │ - Compare/both Q? → inject│
            │   joint-speaker mem       │
            │ - "what X said" Q? → inj  │
            │   verbatim-quote mem      │
            └─────────────┬─────────────┘
                          │
                          ▼
            ┌───────────────────────────┐
            │ LIST WIDENING (Fix #25/31)│  NOT an LLM — pure code
            │ Is this a LIST-Q (martial │
            │ arts / desserts / etc.)?  │
            │   YES → top up to 25 from │
            │         reranker pool     │
            │   NO  → keep as-is (5-8)  │
            └─────────────┬─────────────┘
                          │
                          ▼
              evidence = 5-25 memories
              hand to Generator (Step 4)
```

### Key points

- **Adder rescues by picking from the SAME 150-memory pool** the Selector saw. It's not magic — Adder just notices "this one was important, put it back."
- **Two ways Adder grows the keep set:**
  1. **Rescue** — restore a memory Selector dropped (e.g., the `f` in the diagram)
  2. **Probe** — emit a fresh search query that triggers another recall call; new memories get added to the pool, available for Round 2's Selector

- **Force-include + LIST widening** are pure-code post-processing — they run AFTER the LLM loop, not inside it. They use deterministic regex/intent rules (Fix #28 + Fix #25/#31) to inject critical memories the Selector might miss.

### Trace lines

```
selector iter 1/2 (10s): keep=7 of 150
adder    iter 1/2 (5s):  keep=8 (+1 new)    ← Adder rescued 1
probe    iter 1/2 (0.07s): 'Maria store...' → +3 new
selector iter 2/2 (8s):  keep=7 of 153
adder    iter 2/2 (4s):  keep=7 (+0 new)
evidence: 25 memories passed to generator   ← LIST widening kicked in
```

### Cost

- Round 1: 1 Selector + 1 Adder = 2 LLM calls
- Round 2: 1 Selector + 1 Adder = 2 LLM calls (or skipped via Lever 1)
- **Total: 2-4 LLM calls** (was 6 with the old 3-round default; Option B cut it to 2 rounds).

---

## Interlude: what is "evidence"?

**Evidence = the 5-25 memories that the Selector⇔Adder loop finalized, handed to the Generator as the input it writes the answer from.**

```
[entire DB of thousands of memories]
        ↓ (Step 2: entity filter + vec + BM25 + reranker)
[150-memory pool]
        ↓ (Step 3: Selector⇔Adder + Force-include + LIST widening)
[evidence = 5-25 memories]   ← this is "evidence"
        ↓
Generator writes answer using ONLY these memories
```

**Why call it "evidence"?** Because the Generator's prompt says: *"Answer the question using ONLY the supporting memories below."* Those memories are the *evidence* that justifies whatever answer the Generator writes. Anything the Generator says must be backed by something in the evidence; if it makes up a fact not in evidence, the Verifier catches it.

**Concrete example from a trace:**

```
[prism] evidence: 25 memories passed to generator
[prism]   - [Maria|2023-07-22] had a great experience hiking with her church friends in July 2023
[prism]   - [Maria|2023-06-12] went camping with friends from church in June 2023
[prism]   - [Maria|2023-07-17] played a scavenger hunt at the church-friends picnic...
[prism]   - [Maria|2023-08-05] took up community work with friends from church...
[prism]   ... (21 more)
```

That list of 25 memories = the **evidence** for that question. The Generator reads all 25 and produces: *"Hiking, camping, having a picnic, playing games..."* — every item in the answer must trace back to one of those 25 memories.

**In code:**
- The variable is literally called `evidence` (`src/memgc/agent/prism.py`)
- It's a `list[Memory]` carrying 5-25 `Memory` objects (id + speaker + date + text)
- It's also returned to the user via `answer.memories` so they can see what backed the answer

---

## Step 4. Generator ( LLM = 7 )

**Yes — uses LLM. Runs 7 times in parallel, then votes on the best answer (N=7 self-consistency).**

### The full flow

```
┌──────────────────────────────────────────────────┐
│  Evidence: 5-25 memories from Step 3             │
│  + question                                      │
│  + answer.md prompt rules                        │
└─────────────────────────┬────────────────────────┘
                          │
                          ▼
    ╔══════════════════════════════════════════╗
    ║  Run the SAME LLM call 7 times in        ║
    ║  PARALLEL (N=7 self-consistency)         ║
    ╚══════════════════════════════════════════╝
                          │
        ┌──────┬──────┬───┴──┬──────┬──────┬──────┐
        ▼      ▼      ▼      ▼      ▼      ▼      ▼
     ┌────┐┌────┐┌────┐┌────┐┌────┐┌────┐┌────┐
     │cand││cand││cand││cand││cand││cand││cand│
     │ 1  ││ 2  ││ 3  ││ 4  ││ 5  ││ 6  ││ 7  │
     └────┘└────┘└────┘└────┘└────┘└────┘└────┘
        │      │      │      │      │      │      │
        └──────┴──────┴──┬───┴──────┴──────┴──────┘
                         │
                         ▼
              ┌──────────────────────────┐
              │ VOTE (cluster + pick)    │
              │ - Group candidates by    │
              │   Jaccard token overlap  │
              │   (≥0.5 = same cluster)  │
              │ - Winning cluster = the  │
              │   biggest one            │
              │ - Final answer = longest │
              │   in winning cluster     │
              └──────────┬───────────────┘
                         │
                         ▼
                  final answer string
                  (hand to Verifier)
```

### Generator vs Vote — two separate steps

**Generator WRITES the candidates. The VOTE picks.**

```
GENERATOR (LLM)          → writes 7 candidate answers
                                 ↓
VOTE (code, no LLM)      → picks 1 of the 7 to be final
```

| Who | Does what |
|---|---|
| **Generator (LLM)** | Reads all 25 memories. Writes ONE answer. Runs 7 times in parallel. Output: 7 candidate answers. |
| **Vote (Python code)** | Looks at the 7 candidates. Groups them by similarity. Picks the candidate from the biggest group. No LLM call — just clustering math. |

So the Generator doesn't choose anything — it just writes 7 versions. The Vote is what picks 1 of those 7 to be the final answer.

```
Generator writes:    cand 1, cand 2, cand 3, cand 4, cand 5, cand 6, cand 7
                                          ↓
                         Vote step (plain Python code)
                                          ↓
                                   final answer
```

### Why 7 parallel calls?

**Self-consistency.** LLMs are slightly non-deterministic (temperature, sampling). One call might miss an item; another might add one too many. By running 7 and voting:

- **7/7 unanimous** → very high confidence → Lever 2 SKIPS the Verifier (saves ~6s)
- **5-6/7 agree** → medium confidence → Verifier checks the winner
- **3-4/7 split** → tells us the question is genuinely ambiguous → Verifier is essential

### Concrete trace example

```
generator (8.1s, n=7): 'Hiking, camping, having a picnic, playing games...'
  cand[1]: 'Hiking, camping, having a picnic, playing games...'  ← cluster A
  cand[2]: 'Hiking, camping, having a picnic, playing games...'  ← cluster A
  cand[3]: 'Camping, hiking, having a picnic, playing games...'  ← cluster A
  cand[4]: 'Hiking, camping, having a picnic, playing games...'  ← cluster A
  cand[5]: 'Camping, hiking, having a picnic, playing games...'  ← cluster A
  cand[6]: 'Hiking, camping, having a picnic, playing games...'  ← cluster A
  cand[7]: 'Hiking, camping, having a picnic, playing games...'  ← cluster A
```

All 7 agreed → unanimous → Verifier skipped via Lever 2.

### Cost

- **7 LLM calls per question** — but they run in PARALLEL, so wall time ≈ ~4-8s (one call's latency), not 7×.
- Token cost: ~30K shared input × 1 (same for all 7) + 7 × ~500 output ≈ 33K total per Q.

**Files:** prompt is `src/memgc/prompts/answer.md`, voting logic is `_vote()` in `prism.py`.

---

## Step 5. Verifier ( LLM = 0-1 )

**Yes — Verifier uses LLM (1 call, sometimes skipped).** It's the safety net that checks the Vote's winning answer before sending it back to the user.

### The flow

```
Vote picked final answer
        ↓
VERIFIER (LLM call)
   reads: question + evidence + final answer
   checks against ~9 failure modes
        ↓
   ┌────────────┬─────────────┐
   ▼            ▼             ▼
 PASS       REGENERATE     SKIPPED (Lever 2)
   │            │             │
   │       ┌────▼───────┐     │
   │       │ Generator  │     │
   │       │ runs ONCE  │     │
   │       │ more with  │     │
   │       │ fix_hint   │     │
   │       └────┬───────┘     │
   │            │             │
   └────────────┴─────────────┘
                │
                ▼
           return Answer
```

### What it checks (~9 failure modes from `verifier.md`)

| Mode | Catches |
|---|---|
| TRUNCATED | Answer dropped items from a list |
| FORMAT MISMATCH | Wrong shape (e.g., gave a date when question wanted a name) |
| DATE MATH ERROR | "How long" question with wrong duration math |
| WRONG EVIDENCE | Answer cites a memory that doesn't say what's claimed |
| ABSTRACT THEME | Answer is generic ("share a passion") when gold needs concrete event |
| RELATIVE_TIME_LEAK | Answer says "yesterday" / "last week" instead of resolved date |
| OVER_SPECIFIED_DATE | Answer gives May 16 when memory only said "May" |
| PARAPHRASE_BLOAT | Answer adds words not supported by evidence |
| LIST_TRUNCATION | List answer is too short (Fix #21b) |

### 3 outcomes

- **PASS** → return the answer to user. Done.
- **REGENERATE** → Verifier writes a `fix_hint` like *"missing item Kickboxing"*; Generator runs ONCE more with that hint. **+1 LLM call.**
- **SKIPPED (Lever 2)** → if all 7 Generator candidates were unanimous (e.g., 7/7 identical), trust the unanimous vote and skip the Verifier entirely. Saves ~6s + ~5K tokens.

### Kid analogy

The Verifier is the teacher who reads your final report before you turn it in.
- If it looks good → "submit"
- Something missing → "rewrite this part using this hint"
- If 7 friends already agreed unanimously → teacher trusts the group and skips reading.

### Cost

**0-1 LLM calls** (+ 1 on regenerate). Files: prompt is `src/memgc/prompts/verifier.md`.
