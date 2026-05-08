# Ralph progress log — score lift toward 92%

Each phase appended in order. Most recent at the bottom.

## Baseline (locked)

**85.2%** overall — 81.8% multi-hop, 86.4% single-hop, 84.6% temporal.
Path: pure-Rust `recall()` (multi-query hybrid + LLM expansion + RRF
fusion) + in-Rust cosine vector search + date-resolved extract +
elaborate 7-step answerer prompt + lenient JSON judge prompt.

Last commit before loop: `48bb6be` — revert harmful experiments
(question-signal boosts -2.5pts, profile splice -1.2pts) +
add this loop plan to RALPH_PROMPT.md.

### Phase P0 — confirm baseline holds  (2026-05-08)

- Result: **70/81 = 86.4%** (Δ from baseline: +1.2 — within variance band)
- By category: multi-hop 10/11 (90.9%), single-hop 41/44 (93.2%), temporal 19/26 (73.1%)
- Decision: PASS — baseline confirmed at 85.2% ± 2 pts. No commit (no code change).
- Notes: Temporal swung 84.6% → 73.1% across runs with identical code —
  pure LLM-judge variance. Use 85.2% as the locked baseline for all
  P1–P5 delta comparisons; do not chase per-run temporal noise.
- Log: /tmp/locomo-rust-recall.log (16m48s elapsed)

### Phase P1 — TOP_K 30 → 50  (2026-05-08)

- Result: **72/81 = 88.9%** (Δ from baseline: **+3.7** — clears +1pt threshold)
- By category: multi-hop 10/11 (90.9%), single-hop 42/44 (95.5%), temporal 20/26 (76.9%)
- Decision: **KEPT**. More memories at recall time give the answerer
  better material; multi-hop and single-hop both stay strong, temporal
  drifts within judge variance. Baseline updated → **88.9%**.
- Code change: 1 line — `const TOP_K: usize = 30;` → `50;` in
  rust-now/memgc/examples/locomo_conv1.rs
- Log: /tmp/locomo-rust-recall.log (~17 min elapsed)
- Commit: bb58040

### Phase P2 — episode clustering (MemMachine pattern)  (2026-05-08)

- Result: **69/81 = 85.2%** (Δ from P1 baseline: **-3.7**)
- By category: multi-hop 9/11 (81.8%, -9.1), single-hop 39/44 (88.6%, -6.9), temporal 21/26 (80.8%, +3.9)
- Decision: **DELETED**. Net regression. Session-neighbor expansion
  helps temporal slightly but dilutes single-hop and multi-hop heavily —
  irrelevant session-mates crowd the answerer's context and bury the
  right memory. Reverted in `rust-now/memgc/src/retrieve/mod.rs`;
  comment retained so the next attempt knows the dilution failure mode.
- Code change: ±33-line block in `recall()` (deleted on revert).
- Log: /tmp/locomo-rust-recall.log (~18 min elapsed)
- Commit: f72b3cd
- Baseline still: **88.9%**

### Phase P3 — LLM reranker (Mem0 pattern)  (2026-05-08)

- Result: **35/42 partial = 83.3%** (killed at Q42/81 after 2h15m)
- By category (partial): not aggregated — killed before completion
- Decision: **DELETED on TWO counts**:
  1. Score trend below threshold (89.9% needed; trending 83-90% range)
  2. **Latency unshippable**: ~50s per query vs ~10s baseline (5-6× cost
     per recall). The extra LLM round-trip per question makes recall
     impractical for any production agent budget. Even if score were
     >+1pt, the cost trade-off violates memgc's positioning as a
     fast/cheap memory library.
- Code change: deleted `rust-now/memgc/src/retrieve/rerank.rs` (~92
  lines), removed `pub mod rerank;` from `retrieve/mod.rs`, restored
  recall to direct `take(config.limit)`.
- Log: /tmp/locomo-rust-recall.log (~135 min elapsed when killed)
- Commit: 095b13c
- Baseline still: **88.9%**

### Phase P4 — Mem0 additive extract (ADD/UPDATE/DELETE/NONE)  (2026-05-08)

- Result: **71/81 = 87.7%** (Δ from P1 baseline: -1.2 — fails ≥88% threshold by 0.3pt)
- By category vs P1: multi-hop 10/11 (90.9%, =), single-hop 40/44 (90.9%, **-4.6**), temporal 21/26 (80.8%, +3.9)
- Re-ingested DB: 164 saved + 205 skipped (vs 369 in P1) — additive
  curator collapsed ~55% as dupes/filler. Multi-hop and temporal
  benefited slightly (cleaner graph), single-hop took the hit
  (LLM merged some unique single-hop facts into existing memories).
- Decision: **DELETED**. Net regression. The ~166-line additive code
  +1 LLM call per ingest chunk is not worth -1.2pt at recall time.
- Code change: deleted `pub async fn extract_additive` + helper
  `strip_markdown_fences` + `ADDITIVE_SYSTEM_PROMPT` constant from
  `extract.rs` (~165 lines). Reverted `locomo_ingest.rs` to use
  `extract_with_session_date`. Removed export from `lib.rs`.
- Re-ingest required to restore P1 baseline DB state (~17 min).
- Log: /tmp/locomo-rust-ingest.log (29min P4 ingest), /tmp/locomo-rust-recall.log (16min P4 QA)
- Baseline still: **88.9%**

### Phase P5 — per-actor metadata (speaker tag filter)  (2026-05-08)

- Result (killed early): **13/19 partial = 68.4%** (Δ from P1 baseline: **-20.5**)
- By category at kill: temporal 6/12 (50.0%), single-hop 4/4 (100%), multi-hop 3/3 (100%)
- Decision: **DELETED** — killed at Q19/81 after early trend made
  recovery to ≥88% mathematically implausible. Even winning every
  remaining question would have capped at 75/81 = 92.6%, but the
  trend (8 wrongs in 14 questions) projected ~62/81 = 76% final.
- Failure mode confirmed exactly as predicted: temporal questions
  about Gina ("When did Gina open her clothing store?",
  "When did Gina launch an ad campaign?") returned vague text
  ("after losing her job", "sometime after starting") instead of
  specific dates. The Gina-only filter starved the answerer of the
  date-bearing memories, which were often anchored to envelope text
  or paraphrased third-party facts that didn't carry the
  `speaker:Gina` tag.
- The empty-filter fallback didn't fire often enough — top-50
  filtered candidates almost always included *some* Gina-tagged
  opinion or commentary, locking the filter and hiding the
  date-bearing memory tagged to Jon (who often introduced or
  responded to Gina's events with the date).
- Code change reverted: `locomo_ingest.rs` (~6 lines) and
  `locomo_conv1.rs` (~28 lines). No core changes.
- Re-ingested DB at `locomo_1_rust_v1.db` retains the speaker tags
  from this run but the code no longer reads them — they are dead
  data, harmless. A future re-ingest would drop them.
- Log: /tmp/locomo-rust-ingest.log (29min ingest), /tmp/locomo-rust-recall.log (killed at Q19/81)
- Baseline still: **88.9%** at P1 (commit bb58040)

### Phase P6 — structured event timeline + tightened answerer prompt  (2026-05-08)

- Result (killed early at user's request): **6/10 = 60.0%**
  (Δ from P1 baseline: -28.9 partial, well below variance band)
- By category at kill: temporal 3/6 (50%), single-hop 2/2 (100%), multi-hop 1/2 (50%)
- Decision: **DELETED** at user's request after Q10. Even though the
  combined intervention was researched as +5 to +10pt theoretical lift
  (prompt-edit audit + Mem0-style temporal-graph insight), the
  implementation regressed.
- Components attempted:
  1. **Date-aware partition** in `recall()` — for "When..."
     questions, float memories with `metadata.event_date` set to top.
  2. **Enrichment binary** `examples/locomo_enrich_events.rs` —
     regex over content to populate `metadata.event_date` for 47
     of 365 memories (12.9% — the rest were conversational filler).
  3. **Tightened answerer prompt** — added "DATE-SHAPED QUESTIONS
     DEMAND DATE-SHAPED ANSWERS" rule + Step 5b examples.
  4. **Deterministic tiebreaker** in `merge_by_id_n` — pure
     correctness fix for HashMap iteration nondeterminism (KEPT,
     no score impact expected).
- Failure mode: the partition surfaced *a* date-bearing memory at
  top, but the date often referred to a *different* event than the
  question asked about (e.g. festival → answered with the
  dance-competition date "May 3, 2023" instead of gold "February
  2023"). The tightened prompt forced specific-date commitment,
  which converted prior vague-but-wrong answers into
  confident-but-wrong-date answers. Same wrong-question count, more
  decisive errors.
- Lesson: **partition by date-presence is too coarse**. The right
  refinement would map (event-name → date) at extract time using
  an LLM (Mem0^g triplet store), not regex over content. That's
  P7 territory.
- Code change reverted: prompt edit in `locomo_conv1.rs` (Step 5,
  Step 5b removed); date-partition + `is_temporal_query` helper in
  `retrieve/mod.rs`; enrichment binary deleted. Kept: deterministic
  tiebreaker in `merge_by_id_n` (pure correctness fix).
- Re-ingested DB at `locomo_1_rust_v1.db` retains the 47 enriched
  `metadata.event_date` entries — dead data, harmless.
- Log: /tmp/locomo-rust-recall.log (killed at Q10/81)
- **Final baseline: 88.9% at P1** (commit bb58040)

### Phase P7-light — event-summary BM25 prepend  (2026-05-08)

- Result: **70/81 = 86.4%** (Δ from P1 baseline: -2.5)
- By category: multi-hop 10/11 (90.9%, =), single-hop 40/44 (90.9%, **-4.6**), temporal 20/26 (76.9%, =)
- Decision: **DELETED**. The hypothesis was that pairing each
  date-anchored memory with an LLM-extracted `event_summary` (verb
  phrase, no date) would let recall match the *right* date-bearing
  memory for "When did X..." questions — addressing P6's failure
  where the partition surfaced *a* date-bearing memory but for the
  wrong event. Result: temporal sub-score unchanged at 76.9% — the
  token-overlap between question and 5-8-word event summary was too
  coarse to discriminate similar events. Single-hop dropped 4.6pt
  but the gate triggers ONLY on temporal queries — that drop is
  variance, not causal.
- Components attempted:
  1. New binary `examples/locomo_extract_summaries.rs` — 47 LLM
     calls, ~125s total, populated `metadata.event_summary` for
     every memory that already had `metadata.event_date`.
  2. Recall change: for "When..." queries, BM25-token-overlap-score
     each event_summary against the question, prepend top 3 to the
     hybrid candidate list (deduped by id).
- Lesson: the event_summary phrasing diverged from question
  phrasing too often for raw token overlap to help. e.g. question
  "When did Gina launch an ad campaign for her store?" but the
  matching memory's event_summary was "made limited edition line
  from own collection" (LLM extracted the wrong noun phrase) — no
  overlap, no prepend. Plus: the BM25 needs full IDF weighting +
  semantic rerank to be useful at this scale, which is a much
  bigger code change than P7-light scope allowed.
- Code change reverted: `is_temporal_query` helper deleted, BM25-
  prepend block removed from `recall()`, `Query` import returned to
  `#[cfg(test)]`, `examples/locomo_extract_summaries.rs` deleted.
- Re-ingested DB at `locomo_1_rust_v1.db` retains both
  `metadata.event_date` (47 memories from P6 regex) AND
  `metadata.event_summary` (47 memories from this P7-light run) —
  dead data, harmless.
- Log: /tmp/locomo-rust-recall.log (1071s = 17.8 min)
- **Final baseline: 88.9% at P1** (commit bb58040)

## Final state

All planned phases (P0–P6) plus off-script P7-light tested and
recorded. Best score: **88.9%** at P1 (TOP_K 30→50). Seven attempts
at architectural improvements all regressed or stalled:
- P2 episode clustering: 85.2% (-3.7)
- P3 LLM reranker: 83.3% partial + 5-6× latency
- P4 additive extract: 87.7% (-1.2)
- P5 speaker filter: 68.4% partial (-20.5)
- P6 date partition + prompt: 60.0% partial (-28.9)
- P7-light event-summary BM25 prepend: 86.4% (-2.5)

Conv 1's 81-Q slice appears bounded near ~89% with the current
`recall()` design. To reach 92% likely requires a Mem0^g-style
**entity-graph triplet store** (subject-predicate-object extracted
at ingest, indexed in a real graph, traversed at query time with
semantic-similarity scoring) — which is a substantively larger
architectural change (estimated 4-8 hours, new schema, new extract
prompt format, new Storage trait method) than the iterative tuning
this loop attempted.
