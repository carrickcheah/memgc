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

## Final state

All five phases (P0–P5) tested and recorded. Best score:
**88.9%** at P1 (TOP_K 30→50). All other architectural changes —
episode clustering, LLM reranker, additive extract, speaker filter —
regressed conv 1 score and were reverted. The conv 1 ceiling appears
bounded near ~89% with the current pipeline; reaching 92%+ likely
requires either a different conversation (LongMemEval R@5 was 0.984
on 450 questions) or a substantively different recall pipeline beyond
the iterative tweaks in P0–P5.
