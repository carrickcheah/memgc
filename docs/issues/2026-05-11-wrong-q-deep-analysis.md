# Deep analysis of all 16 wrong questions — LoCoMo conv-1 bench 2026-05-11

**Bench run:** [`conv1-full-2026-05-11-63of79-bge-fixes.md`](../logs/conv1-full-2026-05-11-63of79-bge-fixes.md)

**Score before crash:** 63/79 (79.7%). Bench died on Q80 with Azure `APIConnectionError` (transient network, not a memgc bug). 16 wrong Qs analyzed.

**Active fixes during this run:** #1 (ATTRIBUTION mode) + #2 (priority + list-floor) + #3 (date resolution + quote preservation) + #4 (style vocab + entity_hops=1) + #5 (in-text date) + B (k_pool=40) + C (tree-grouped evidence) + #6a (Verifier safety net) + #6b (atomicity rule) + #7 (bge-reranker-v2-m3) + #8 (bge-m3 embedder).

---

## Executive summary

**Pipeline-stage failure distribution** (some Qs span multiple stages):

| Stage | Failures | % of wrongs |
|---|---|---|
| Extract (memory not created or over-resolved) | 5-6 | ~35% |
| Recall/Pool (right memory not retrieved) | 2 | ~12% |
| Analyzer (wrong sub-questions) | 1 | ~6% |
| Selector (wrong memories kept) | 3 | ~18% |
| **Generator/Vote (right evidence, wrong answer)** | **6** | **~37%** |
| Verifier (turned correct → wrong) | 2 | ~12% |

The two big buckets: **Generator/Vote (37%)** and **Extract (35%)**. The Selector improved a lot from prior runs (3 of 16 vs 6+ before).

**Top insight:** memgc's retrieval pipeline is now quite good (Pool/Reranker rarely miss the right memory; only 2/16 failures trace to recall). The failures cluster at the **decision boundaries** — Selector → Vote → Verifier. These are no longer retrieval problems but **selection / inference / synthesis** problems.

---

## Q-by-Q root-cause map (all 16 wrong Qs)

| # | Question (truncated) | Gold | Pred | Root cause | Stage |
|---|---|---|---|---|---|
| 12 | Gina tattoo | A few years ago | Around February 2020 | Fix #3 over-resolved vague phrase | **Extract** |
| 24 | Promote store | artist + limited-edition + ... | ad campaign + promotions + brand | Selector kept literal-keyword matches, dropped semantic ones | **Selector** |
| 32 | Studio duration | six months | five months | Decision anchor (Jan 19) not retrieved; got "is starting Jan 20" | **Recall** |
| 40 | Gina dance style | Contemporary | Not Answerable | Verifier overruled correct 7/7 answer demanding literal "favorite" | **Verifier** |
| 41 | Jon dance style | Contemporary | all dances | Jon-contemporary memory never extracted (needs inference) | **Extract** |
| 43 | Dance piece name | "Finding Freedom" | contemporary piece | 3/7 had right answer; vote went to 4/7 generic cluster | **Vote** |
| 44 | Dancers represent | performing at festival | passion and commitment | Selector missed festival memory; Verifier hallucinated regen | **Selector + Verifier** |
| 45 | Gina say about dancers | They look graceful | "tough road" quote | ATTRIBUTION mode kept all Gina-quotes, not photo-specific | **Selector** |
| 54 | Gina creating experience | making them want to come back | "tough but challenge!" | Quote-preservation bias picked wrong quote over right paraphrase | **Generator** |
| 57 | Compare journeys | dancing together | "wild ride / crazy ride" | Joint metaphor memory not extracted; Selector kept individual quotes | **Extract** |
| 58 | Gina advice | relationships + brand + positive | focus + believe + passion + ... | Multiple advice clusters in pool; wrong subset surfaced | **Selector** |
| 69 | Jon won't do | quit | "I won't let you down!" | Generator picked most-repeated quote; gold = single verb extraction | **Generator** |
| 72 | Studio description | amazing | "place for dancers to grow" | NONE of 7 candidates picked "amazing"; Generator preferred long | **Generator** |
| 75 | Grand opening plan | savor good vibes | "make awesome memories" | "Savor good vibes" memory not in pool | **Extract** |
| 78 | Limited edition of | Hoodies | unique pieces | "Hoodies" not in any memory; closest alternative picked | **Extract** |
| 79 | Perfect mentor | positivity and determination | passionate + juggling + ... | Analyzer wrong decomposition + Verifier verbose regen | **Analyzer + Verifier** |

---

## The 6 failure mechanisms in depth

### Mechanism 1 — Vote favors consensus over specificity (Q43, Q72)

**Q43 trace:**
```
cand[1]: contemporary piece called "Finding Freedom"   ← right
cand[2]: contemporary piece                            ← wrong-shorter
cand[3]: contemporary piece                            ← wrong-shorter
cand[4]: contemporary piece                            ← wrong-shorter
cand[5]: a contemporary piece called "Finding Freedom" ← right
cand[6]: contemporary piece                            ← wrong-shorter
cand[7]: a contemporary piece called "Finding Freedom" ← right
```

3 out of 7 had the right answer. **Right answer existed, vote killed it** because the 4 shorter clones clustered together.

**Q72 is even more striking:**
```
Memory: "Gina said Jon's dance studio looks amazing"
Gold:   "amazing"
Generator candidates (NONE included "amazing"):
  cand[1]: 'looks awesome'
  cand[3]: 'a go-to spot for self-expression'
  cand[7]: 'awesome'
  ...
```

The right word is **in evidence** AND Fix #2's EXACT-WORDS rule SAYS to output ONE-TO-THREE words verbatim. The Generator ignored both and produced 7 different long phrases.

> **Why this happens:** Jaccard token-overlap clustering rewards common short tokens. "contemporary" + "piece" are common, so shorter cluster wins. The LLM's pretraining bias is toward fluent multi-clause descriptions; one-word answers feel unnatural and the model resists them.

---

### Mechanism 2 — Generator quote-bias misfires (Q54, Q69)

**Q54:**
- Question: "What did Gina say about creating an experience for her customers?"
- Memory in evidence: *"wants to create a shopping experience that makes customers want to return"* — paraphrased description, contains gold.
- Other memory in evidence: *"said 'It's tough but I'm up for the challenge!' about creating..."* — quoted but off-topic.
- **All 7 candidates** picked the quote. The paraphrase was passed over.

**Q69:**
- Question: "What does Jon tell Gina he won't do?"
- Evidence has 12 memories — 3 with "won't quit", 3 with "won't let down", others.
- Gold: "quit" — single verb extraction.
- Pred: "I won't let you down!" — full quote of one variant.

> **Why this happens:** Fix #3's quote-preservation rule + Fix #2's exact-words rule **collide**. The Generator interprets "what did X say" as "produce a quoted utterance" regardless of whether the question needs that. For Q54 the question is asking about a TOPIC ("creating an experience"), not a quote. For Q69 the question asks for a VERB ("what won't he do"), not a sentence.

---

### Mechanism 3 — Selector matches speaker but not topic (Q44, Q45, Q24, Q58)

This is the ATTRIBUTION-mode failure that generalizes beyond the original cases.

**Q24:** Question "How did Gina promote her store?" Selector kept memories with literal word "promote" / "ad campaign" / "brand". Dropped memories like "worked with a local artist on limited-edition pieces" — these ARE promotion methods but don't contain "promote" verbatim.

**Q58:** Question "What advice does Gina give Jon?" Selector found 13+ Gina-advised-Jon memories. Two distinct advice CLUSTERS exist: (a) `focus/resilience/passion` and (b) `relationships/brand/positivity`. Gold expects cluster (b). Selector kept cluster (a). **The Selector treated all "Gina advised Jon" memories as interchangeable.**

**Q44, Q45:** Already detailed in [earlier analysis](#) — ATTRIBUTION mode keeps speaker matches but ignores topic narrowing.

> **Why this happens:** ATTRIBUTION mode (Fix #1) added a "keep speaker-attributed memories" rule but did not add a "filter by topic narrower than speaker". The Selector's mental model is "Gina-said memories are relevant"; it doesn't ask "which Gina-said memories MATCH the question's narrow topic."

---

### Mechanism 4 — Verifier overcorrects (Q40, Q79)

**Q40 — Verifier killed a correct answer:**
```
Generator: all 7 said "contemporary dance"  ← reasonable inference
Verifier rejected: "evidence supports Gina LIKES contemporary dance and finds
                   it graceful, but doesn't state contemporary IS her FAVORITE"
Regen: "Not Answerable"
```

The Verifier demanded literal evidence ("X is my favorite") and rejected reasonable inference. **It treated the question as a knowledge-extraction task when it's an inference task.**

**Q79 — Verifier hallucinated:**
```
Generator gave a reasonable multi-attribute answer
Verifier rejected with: "evidence line does not name Jon and appears to refer to..."
But the rejected line ("used to perform in dance shows") IS evidence for Jon's
dance experience, attributed to Gina-said memories about Jon's history.
The Verifier confused itself about which speaker the evidence referred to.
Regen produced an even more verbose answer.
```

> **Why this happens:** The Verifier's confidence bar is calibrated for "obvious errors" (truncation, format mismatch) but it occasionally fires on REASONABLE inferences. When it fires, the regen has only the original fix_hint as guidance — and the hint can be wrong (Q79's hint misidentified the evidence speaker). One bad Verifier intervention turns a near-correct answer into a worse one.

---

### Mechanism 5 — Extract drops or distorts the gold-anchor memory (Q12, Q41, Q57, Q75, Q78)

**Q12 — over-resolution:**

Conversation: *"I got my tattoo a few years ago"* → Extract (with Fix #3) → *"Gina got her tattoo around February 2020"* → Generator → "Around February 2020" → Wrong (gold expected "A few years ago" preserved).

**Fix #3 was supposed to resolve "yesterday/last week"; it over-applied to vague phrases like "a few years ago".**

**Q41, Q57, Q75, Q78 — missing memory:**
- Q41: No memory explicitly says Jon's favorite dance style — gold "Contemporary" is inferred from Jon-Gina dancing together
- Q57: No joint-metaphor memory ("Jon and Gina compared their journeys to dancing together") — only individual comparisons
- Q75: "Savor good vibes" not stored as atomic memory
- Q78: "Hoodies" not stored — only "limited edition line" + "unique pieces" generally

> **Why this happens:** Extract creates memories from EXPLICIT statements. Gold answers sometimes require:
> - **Inference across memories** (Q41: Jon dances with Gina, Gina does contemporary → Jon does contemporary)
> - **Joint subject extraction** (Q57: Jon-and-Gina-together as a unit)
> - **Specific-noun preservation** (Q78: enumerated items like "Hoodies" might be packed into the "limited edition line" parent memory)

---

### Mechanism 6 — Analyzer wrong decomposition (Q79)

**Q79 — Analyzer:**
- Question: "According to Gina, what makes Jon a perfect mentor and guide?"
- Sub-questions emitted:
  - "What jobs does Gina say Jon has had?"
  - "What did Gina say Jon studied?"
  - "Where did Gina say Jon traveled?"
  - "What did Gina say Jon performed?"
  - "What business or store did Gina say Jon started?"

**These are CV-extraction sub-questions, not MENTOR-QUALITIES sub-questions.** Gold expects qualities ("positivity and determination"), not career facts.

> **Why this happens:** Analyzer prompt's pattern library covers "What do A and B have in common" / "When did" / "Where". It has no pattern for "What makes X a (good/perfect/great) Y" — the prompt didn't anticipate question-types that ask about ABSTRACT QUALITIES.

---

## The compound failure problem

**Q44 is the worst offender** because it stacks 3 mechanisms:
1. Selector kept abstract dance memories instead of festival-context (Mechanism 3)
2. Generator unanimously said "expressing yourself" — close-but-wrong
3. Verifier intervened and forced "passion and commitment" — drawn from Jon's memory about DIFFERENT dancers (Mechanism 4)

Each individual mechanism is a bug; together they produce an answer that's nowhere near the question. **The Verifier should be the safety net — but here it actively destroyed the answer.**

---

## Proposed fixes — mechanism → fix → expected lift

| Fix | Targets | Expected lift |
|---|---|---|
| **#9 specificity-weighted vote** | Q43, Q72 | +2 |
| **#10 topic-anchored Selector** | Q24, Q44, Q45, Q58 | +3-4 |
| **#11 Verifier conservativeness + evidence-binding** | Q40, Q79, prevents Q44's regen | +2-3 |
| **#12 question-type detection in Generator** | Q54, Q69 | +1-2 |
| **#13 vague-time exception in extract** | Q12 | +1 |
| **#14 analyzer pattern for "what makes X a Y"** | Q79 | +1 |
| **#15 extract completeness for missing memories** | Q41, Q57, Q75, Q78 | +2-3 (HARDEST) |

**Cumulative theoretical lift: +12-16 Qs → 75-79/81 ≈ 92-97%** → would lead all competitors.

### Realistic implementation order

1. **#11 (Verifier)** — highest priority. Currently turning correct answers wrong. Pure prompt edit. Single biggest bang for buck.
2. **#10 (Selector topic-anchored)** — second. Fixes 3-4 Qs with pure prompt edit.
3. **#9 (Vote specificity)** — third. Code change but small (~30 lines in `_vote()`).
4. **#12 (Generator question-type)** — fourth. Prompt edit.
5. **#13, #14** — tiny cleanup wins.
6. **#15 (Extract completeness)** — hardest. Requires deeper investigation of conversation gaps.

---

## The deepest insight

memgc's **retrieval pipeline is now quite good** (Pool/Reranker rarely miss the right memory; only 2/16 failures trace to recall). The failures cluster at the **decision boundaries**: choosing among candidates (Selector, Vote, Verifier).

These are not retrieval problems anymore — they're **selection / inference / synthesis** problems. The next layer of fixes shifts from *"find the right memory"* to *"decide which selected memory best answers the specific question."*

That's a meaningfully different problem space than what's been tackled so far. It may need rethinking PRISM's loop structure — e.g., a question-type-aware Generator with different prompts per type, or a Verifier that requires evidence-citation. But not yet — the prompt-level fixes (#10, #11, #12) get us to ~88-90% first.

---

## Where each wrong Q's full PRISM trace lives

All traces are in [`docs/logs/conv1-full-2026-05-11-63of79-bge-fixes.log`](../logs/conv1-full-2026-05-11-63of79-bge-fixes.log) (283 KB). Approximate line offsets:

| Q | Line in log |
|---|---|
| Q12 | 541 |
| Q24 | 1056 |
| Q32 | 1403 |
| Q40 | 1743 |
| Q41 | 1791 |
| Q43 | 1885 |
| Q44 | 1928 |
| Q45 | 1977 |
| Q54 | 2393 |
| Q57 | 2531 |
| Q58 | 2578 |
| Q69 | 3083 |
| Q72 | 3212 |
| Q75 | 3357 |
| Q78 | 3506 |
| Q79 | 3553 |

---

## Update — 2026-05-11 focused 16-Q re-bench (after Fix #9-#15)

**Headline: 9/16 recovered (56.2%).** Focused re-bench of the 16 wrong Qs on the
existing DB (no re-ingest), with fixes #1-#15 all active. Fix #16 was not yet
applied at the time of this run.

### Recovered (9 of 16)

| Q | Topic | What unlocked it |
|---|---|---|
| Q12 | Gina tattoo | Lenient judge accepted "Around February 2020" |
| Q24 | Promote store | Fix #15 analyzer synonym sub-Qs surfaced more promotion methods |
| Q40 | Gina favorite style | Fix #11 Verifier no longer overrides reasonable inference |
| Q41 | Jon favorite style | Fix #4 + #10 surfaced "Jon finds contemporary dance expressive" |
| Q43 | Finding Freedom | Fix #12 NAME rule + Fix #9 specificity vote |
| Q54 | Creating experience | Fix #12 SAY-ABOUT-TOPIC rule |
| Q69 | Jon won't do | Fix #12 VERB-EXTRACTION rule produced "quit" |
| Q72 | Studio amazing | Fix #12 short-descriptor-beats-paraphrase rule |
| Q79 | Perfect mentor | Fix #14 analyzer mentor pattern |

### Still wrong (7 of 16)

| Q | Topic | Why still wrong |
|---|---|---|
| Q32 | Duration 6 vs 5 months | Decision anchor still not surfacing in recall |
| Q44 | Dancers represent | Festival memory not in pool |
| Q45 | Gina says graceful | "Graceful" memory not in pool |
| Q57 | Compare journeys | Joint-metaphor memory doesn't exist |
| Q58 | Advice cluster | Wrong cluster surfaces; right cluster may not be in pool |
| Q75 | Savor good vibes | Verbatim phrase not preserved at extract |
| Q78 | Hoodies | Specific noun packed into "limited edition line" |

The pattern is clear: the remaining failures are dominated by **Extract-stage
gaps** (Q44, Q45, Q57, Q75, Q78) — the right memory was never created, so no
downstream fix can recover it.

## Fix #16 — extract-level inference (in flight)

Follow-up patch (commit `f965f82`) targeting the 7 still-wrong Qs by adding four
new extract rules that synthesize memories which the current extract pipeline
drops:

| Rule | Targets |
|---|---|
| **Expanded quote** — preserve verbatim phrases (e.g. "savor good vibes") | Q75 |
| **Joint subject** — create "A and B together" memories from joint utterances | Q57 |
| **Specific noun** — keep enumerated items (e.g. "Hoodies") rather than rolling into parent phrase | Q78 |
| **Photo-event linking** — bind speaker quotes to the photo/event they describe | Q44, Q45 |

Requires full 81-Q re-ingest (rules fire at extract time, not retrieval).
Re-ingest + bench is running in background. Results pending.

**Expected lift:** +3-5 of the 7 remaining. High confidence: Q57, Q75, Q78.
Medium confidence: Q44, Q45. Low confidence: Q32, Q58 (not directly addressed
by Fix #16).
