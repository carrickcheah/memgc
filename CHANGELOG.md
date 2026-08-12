# Changelog

All notable changes to memgc are documented here.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed

- **I2 — gate semantic consistency between `explain()` and the orchestrator.**
  `explain().would_archive` (and the reported `min_recall_count` gate) now feeds
  `RecallSignals.total_hits` (the `memory_recall_log` COUNT the dream pipeline
  uses) to `PromotionGates.archives()` instead of the denormalized
  `Memory.recall_count` column. The two can diverge, so `explain()` could
  predict an archive decision `dreaming()` would not actually take.

## [1.0.0a2] - 2026-05-18

Bench-driven production fixes. The 2026-05-18 v1.0a1 bench gate
(LoCoMo conv-1, 81 Qs) revealed 3 of 4 gates failing: overall Δ −6.2pt,
single-hop −9.1pt, latency +34%, plus a bench script crash on FINAL.
This release addresses the 9 known v1 review blockers + 2 new bugs
the bench surfaced.

### Fixed

- **I4 — canonical MERGE row embeddings.** Canonical `kind='summary'` rows
  now embed via the actual `embedder.embed_one(canonical_text)` instead of
  `[0.0] * 1024` placeholder. Restores vector recall for MERGE outputs —
  largest contributor to the v1.0a1 single-hop regression.
- **Recall isolation for insights/narrative.** `_recall()` SQL filter
  now includes `kind IN ('extracted', 'summary')` in both `search_vec`
  and `search_bm25`. Before this fix, `kind='insight'` (pending) and
  `kind='narrative'` (diary) rows leaked into evidence and polluted answers.
- **I3 — MERGE archive_ids now respect PromotionGates.** A "hot" member
  of a merge cluster (recall_count ≥ 1, or any distinct query, or
  score ≥ min_score) stays active even when the cluster MERGEs.
- **I1 — insight tokens counted once per call.** New `InsightSessionResult`
  type carries call-level tokens; `InsightFact` no longer per-fact stamps.
  Was overcounting by N× (number of facts returned per call).
- **C2 — `timeout_s` parameter actually enforced.** Pipeline body wrapped
  in `ThreadPoolExecutor.result(timeout=...)`. A hung LLM no longer hangs
  the entire pipeline forever.
- **C3 — `on_event` callback fires per phase boundary as documented.**
  New `_emit(...)` helper invokes the callback wrapped in
  `contextlib.suppress(Exception)` so user-callback bugs never crash
  the pipeline.
- **I8 — `PRAGMA foreign_keys = ON` set on every `Storage` connection.**
  Schema declared FKs (`dream_decision → dream_log`, `memory_provenance`)
  weren't actually enforced before this; orphan rows went undetected.
- **Bench script `KeyError('threshold')`** on the FINAL print — legacy
  v0.4 dict key. Now uses `.get()` and v1-shape keys.

### Changed

- **Default `PromotionGates.min_score` 0.10 → 0.15** — bench-tuned from
  the 2026-05-18 LoCoMo conv-1 run. Protects borderline rows that
  single-hop questions depend on without softening the archive gate
  beyond the no-op threshold (still well above the speaker-floor of 0.017).

### Added

- `data/locomo-cache/` (gitignored) for persistent LoCoMo ingest DBs.
  Bench `--skip-ingest` now auto-falls back to this cache, saving ~10 min
  per run vs the v1.0a1 default of `/tmp/memgc-py-locomo{N}.db` which
  can be wiped.

### Removed

- Dead v0.4 `schema.DreamStats` block (C4 — 42 lines). The v1 `DreamStats`
  has lived at `dream.types.DreamStats` since v1.0a1; the schema.py copy
  had zero callers.

### Tests

- 170 → 182 tests (12 new regression guards covering each fix).
- Lint clean, mypy clean.

### Bench

- See `docs/logs/dreaming-v1a2-2026-05-18-locomo81.log` for the v1.0a2
  gate verification run. Comparison against v1.0a1 (68/81) and no-dream
  baseline (73/81) in the FINAL block.

## [1.0.0a1] - 2026-05-16

### Added

- **Agentic dreaming pipeline** — `mc.dreaming()` now runs a three-phase
  (Light / REM / Deep) agentic pipeline that produces a NEW output DB
  instead of mutating the input. Output is reviewable; original DB is
  bit-for-bit unchanged after the call.
- `mc.dreaming(into=path, instructions=..., sessions=[...])` accepts an
  operator-supplied free-text instructions string and an optional list of
  extra sessions to mine for insights.
- 6-component weighted score (frequency, relevance, recency, query
  diversity, consolidation, conceptual). Speaker is now excluded from
  conceptual — closes Gap A from `docs/architecture/DREAMING_FLOW.md`.
- New tables: `session`, `session_message`, `memory_provenance`,
  `memory_recall_log`, `dream_log`, `dream_decision`. Migration on
  `MemGC.open()`.
- `Memory.kind` column distinguishes `extracted` / `summary` / `insight` /
  `narrative`. Insights are non-recallable until promoted.
- `Memory.promoted_at` distinguishes short-term provisional memories
  from long-term durable ones.
- `mc.explain(selector)` returns per-memory score components, gate
  evaluation, and last dream decision. Selector matches by UUID,
  text substring, or entity name.
- `mc.health(deep=, fix=)` probes DB state with optional live embedding
  roundtrip + legacy timezone fix-up.
- Dream Diary — markdown narrative file emitted alongside every dream.
- New return type `Dream` wrapping `DreamStats` + status + error + paths.
- `extract()` bumps `Memory.version` on dedup-merge (closes Gap B);
  optionally accepts `session_id` for provenance.
- `extract()` persists session transcripts via `session` + `session_message`
  + `memory_provenance` tables for dreaming's REM phase to mine.

### Changed (breaking)

- `mc.dreaming(threshold=, half_life_days=, weights=, dry_run=)` →
  `mc.dreaming(into=path, instructions=, sessions=, gates=, ...)`.
- Return type `DreamStats` → `Dream` (DreamStats lives at `.stats`).
- `dry_run` removed; the new output-DB pattern is the preview.

### Removed

- Old `memgc.dreaming` module (replaced by `memgc.dream` package).
- `DreamStats(threshold=, half_life_days=)` fields (echo of the
  parameters now lives in the `dream_log` row).

### Migration

```python
# v0.4.x
stats = mc.dreaming(threshold=0.075)
print(stats.archived)

# v1.0
dream = mc.dreaming(into="memory.dreamed.db")
if dream.status == "completed":
    print(dream.stats.archived)
    mc2 = MemGC.open(dream.output_path)
```

## [Unreleased]

### Dream (in-progress — see [docs/plans/2026-05-12-dreaming-full-implementation.md](docs/plans/2026-05-12-dreaming-full-implementation.md))

Pending the commit-5 bench gate (the new score must match or beat the
no-dreaming baseline of 60/81 on LoCoMo conv-1 with no category dropping
more than 5 points). When that gate passes the changes below ship as
`v0.4.0`.

## [0.4.0a1] — 2026-05-12

### Changed (BREAKING)

- **`MemGC.dreaming()` now returns `DreamStats`, not `int`.** The bare int
  return through v0.3.x was a dead-end: operators couldn't see *which*
  rows were archived, how long the dreaming took, or what threshold ran.
  `DreamStats` exposes scanned / archived / kept counts, elapsed time,
  the threshold + half-life used, the list of archived memory IDs, and
  a `dry_run` flag. `str(stats)` returns an operator-friendly summary
  line. Migration is one line: `archived = mc.dreaming()` →
  `stats = mc.dreaming(); archived = stats.archived`.

- **`dreaming()` score model: 2-factor → 4-component weighted sum.** Replaces
  the v0.3.x `(recall_count + 1) · exp(-age/half_life)` formula with a
  weighted sum of four components, each normalized to `[0, 1]`:
  - **frequency** (0.40): `log1p(recall_count) / log1p(10)` — saturates at 10 recalls
  - **recency** (0.30): `exp(-ln(2) · age_days / half_life_days)` — *true half-life* math (see below)
  - **consolidation** (0.20): `(version - 1) / 5` — system-revisit proxy via `Memory.version`
  - **conceptual** (0.10): `entity_count / 6` — entity-graph density via the v0.3 `memory_entity` JOIN

  Port of the Rust M7b prototype (PLAN.md §163), honestly missing the two
  components whose signals don't exist in the current schema:
  `relevance` (per-recall cosine similarity) and `diversity` (distinct
  query hashes). Both are deferred until the schema gains the needed
  columns. Weights renormalize the Rust M7b ratios across the four
  components we kept.

- **Half-life math fix.** v0.3.x's `exp(-age/half_life)` is e-folding
  time, not half-life. At `age = 90` (the documented "half_life"), the
  formula returned `1/e ≈ 0.368`, not `0.5`. v0.4.0 uses
  `exp(-ln(2) · age / half_life)` so the parameter name matches the math
  — at `age = 90` the recency component is exactly `0.5`. Absolute decay
  rates change; the bench validates the new defaults don't regress
  LoCoMo answer quality.

- **`DEFAULT_THRESHOLD` lowered from `0.10` to `0.05`.** The old default
  was sized for the unbounded `(recall_count + 1) · decay` score. The
  new score lives in `[0, 1]`, so `0.05` is the rescaled equivalent
  ("kill rows in the bottom 5% of the score distribution").

### Added

- **`dry_run=True` parameter on `dreaming()`.** Preview a dreaming without DB
  writes. Returns the same `DreamStats` shape (with `dry_run=True` and
  `archived_ids` populated) so callers can inspect the would-be
  archived set before committing.

- **`ScoreWeights` dataclass.** Per-component weight override:
  `mc.dreaming(weights=ScoreWeights(frequency=0.5, recency=0.3,
  consolidation=0.15, conceptual=0.05))`. Weights must sum to 1.0
  (enforced in `__post_init__`).

- **`Storage.archive_many(ids)`.** Batch-archive helper used by `dreaming()`
  internally. One commit per dreaming, not one per archived row. Pure SQL,
  no schema change.

- **`Storage.entity_counts_for(memory_ids)`.** Batched GROUP BY JOIN
  returning `{memory_id: entity_count}`. Used by the conceptual
  component to avoid N+1 queries during scoring.

- **Dream bench harness in `examples/locomo_conv1.py`.** Five new flags
  (`--dreaming-bench`, `--dreaming-bench-seed`, `--dreaming-bench-fraction`,
  `--dreaming-bench-days`, `--dreaming-bench-threshold`,
  `--dreaming-bench-half-life`). Synthetically ages a fraction of the DB
  (default 50%, 250 days, seeded `random.Random(42)`) then runs dreaming
  before answering. Reports a `DreamStats` summary line in the final
  bench output. Default `HF_HUB_OFFLINE=1` so cached bge-m3 +
  reranker load without Hub round-trips.

- **`DreamStats`, `ScoreWeights`, `DEFAULT_THRESHOLD`,
  `DEFAULT_HALF_LIFE_DAYS` exported from `memgc.__init__`.**

### Known limitations

- **`Memory.version` is not bumped by `extract()`.** The `consolidation`
  component reads `(version - 1) / 5`, so on LoCoMo-style ingest
  (where every memory is born with `version = 1`) the consolidation
  component contributes 0 to the score. The wiring exists; the
  signal will activate when `extract()` learns to bump `version` on
  lineage updates. Tracked as a follow-up.

### Migration from v0.3.x

```python
# Before (v0.3.x)
archived = mc.dreaming()
print(f"archived {archived} rows")

# After (v0.4.0)
stats = mc.dreaming()
print(stats)                         # 'dreaming: scanned=... archived=... kept=... ...'
# or: print(f"archived {stats.archived} rows")
```

Other call sites — including `examples/locomo_conv1.py` and the test
suite — were updated in this same release.

---

## [0.3.7] — 2026-05-11

Audit-trail hardening; widen except clauses for reliability; add
`.env.example`; public-API tests.

## [0.3.6] — 2026-05-10

Recall pool widened to 40; default `entity_hops` to 0 (HyperRAG opt-in).
LoCoMo conv-1 baseline: **60/81 (74.1%)** on lenient judge.

## [0.3.0] — 2026-05-04

Entity index (Mem0-style) shipped. `extract()` populates
`memory_entity`, `answer()` narrows recall by entity-id JOIN before
vec/BM25 fusion. v0.3.7 HyperRAG: pairwise `entity_edge` edges enable
1-hop multi-hop bridging.

## [0.2.0] — 2026-04

`answer()` merges retrieval + synthesis. Private `_recall()` primitive.
PRISM agentic loop ships.

## [0.1.0] — 2026-03

Initial Python implementation. Five public methods
(`open` / `extract` / `consolidate` / `dreaming` / `answer`). sqlite-vec +
FTS5 hybrid storage. LoCoMo conv-1 bench harness.
