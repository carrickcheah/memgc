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
- Baseline still: **88.9%**
