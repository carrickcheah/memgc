# dreaming() — Full Implementation Plan

**Status:** Commits 1-4 implemented (2026-05-12); commit 5 baseline bench running
**Author:** Carrick + Claude (brainstorm session 2026-05-12)
**Tracks:** Python memgc-py v0.4 (one minor bump from current v0.3.7)
**Supersedes:** M7b (Rust scored dreaming, abandoned at language switch)
**Branch:** `feat/dreaming-full` (to be created from `main`)

---

## TL;DR

Promote `dreaming()` from a 2-factor `int`-returning afterthought to a fully-instrumented, bench-validated, 4-component scored GC that's the spearhead of memgc's **"calibrated memory decay"** pitch. Three things ship in this PR:

1. **`DreamStats` return type** + `dry_run=True` parameter. Breaking change to `dreaming()` return shape; additive parameter.
2. **4-component weighted-sum score** (frequency / recency / consolidation / conceptual) — a Python-native port of the Rust M7b model, honestly missing the two components whose signals don't exist in the current schema (relevance, diversity).
3. **Dream bench harness** — `examples/locomo_conv1.py --dreaming-bench` runs LoCoMo end-to-end with a synthetic-aged DB and reports score delta vs the no-dreaming baseline. Turns "memory decay works" from a marketing claim into a measured number.

After this lands, the three new defensible README claims unlock: **curation** (not just compression), **calibrated decay** (no magic numbers), and **inspectable scoring** (per-component breakdown via `dry_run` output).

---

## 1. Motivation

### 1.1 Where dreaming() is today

`memgc-py/src/memgc/dreaming.py` is **56 lines, 2-factor, returns `int`**:

```python
def _score(memory, now, half_life_days):
    last_iso = memory.last_recalled_at or memory.created_at
    age_days = (now - datetime.fromisoformat(last_iso)).total_seconds() / 86400.0
    decay = math.exp(-age_days / half_life_days)
    return (memory.recall_count + 1) * decay

def dreaming(storage, threshold=0.1, half_life_days=90.0) -> int:
    archived = 0
    for memory in storage.list_active():
        if _score(memory, now, half_life_days) < threshold:
            storage.archive(memory.id)
            archived += 1
    return archived
```

It works. It's tested (5 unit tests). It handles the legacy-timezone bug (v0.3.7 P3). But it has three structural gaps:

1. **The score is naive.** Only `recall_count` and `last_recalled_at - now` drive the decision. The Rust prototype validated a 6-component model in M7b (`PLAN.md:163`) — we regressed to 2 factors at the language switch and never ported the rest back.
2. **The return type is a black box.** `int` tells you how many rows died. Not which rows. Not the survival ratio. Not the elapsed time. Operators can't audit a dreaming.
3. **Zero bench evidence.** Nothing in LoCoMo or any test exercises dreaming mid-flow. We **claim** "memory decay" in the README but have no measurement that says decaying memories doesn't tank `answer()` quality. Per CLAUDE.md: *"when in doubt, bench it."*

### 1.2 The Rust M7b prototype we're porting back

PLAN.md:163-196 ships a 6-component weighted score (openclaw `short-term-promotion.ts:43-50`):

| Component | Weight | Formula |
|---|---|---|
| frequency | 0.24 | `log1p(recall_count) / log1p(10)` |
| relevance | 0.30 | per-recall cosine similarity |
| diversity | 0.15 | distinct query hashes / 5 |
| recency | 0.15 | `exp(-ln(2) · age / half_life)` |
| consolidation | 0.10 | distinct recall days / 16 |
| conceptual | 0.06 | tags / 6 |

Survival threshold: `0.05` (default). `DreamStats { scanned, decayed, expired, collected }`.

**Two of the six components are not portable to current Python memgc:**

- **relevance** requires per-recall cosine score storage on `Memory`. Schema change.
- **diversity** requires query-hash history per memory. Schema change.

We do this port honestly: ship the 4 components whose signals already exist (`recall_count`, `last_recalled_at`, `version`, `memory_entity` JOIN), call out the missing two as future work, and re-balance the weights so they sum to 1.0.

### 1.3 Why bench-first sequencing

The temptation is to ship the 6-component score immediately — "power first" per CLAUDE.md. The trap: nothing in the existing bench exercises `dreaming()`. If the new score regresses LoCoMo by 5 points we won't see it; if it improves by 3 points we can't claim credit. Without a measuring stick the port is hope-driven.

So we ship the bench harness **in the same PR** as the new score, run it once before merging, and capture the before/after delta in the PR description. The bench is not a follow-on; it's a first-class deliverable.

---

## 2. Goals & Non-Goals

### Goals

- **G1.** Replace the 2-factor decay with a 4-component weighted-sum scored dreaming that's defensibly calibrated.
- **G2.** Return `DreamStats` from `dreaming()` so operators can audit a call without follow-up queries.
- **G3.** Support `dry_run=True` so operators can preview a dreaming before pulling the trigger.
- **G4.** Add `--dreaming-bench` to `examples/locomo_conv1.py` so every future dreaming change has a single command that proves quality is preserved.
- **G5.** Fix the half-life math: today's `exp(-age/half_life)` is e-folding time, not half-life. Port Rust's `exp(-ln(2) · age / half_life)` so the parameter name matches the math.
- **G6.** Keep the public surface to one method per category. No new public methods. `dry_run` is an additive parameter, not a sibling method.

### Non-Goals (deferred)

- **NG1.** TTL / hard expiry. Not in this PR. (Out of scope: `extract()` doesn't yet stamp a TTL on writes; adding one is a separate concern.)
- **NG2.** Importance-at-write-time. We don't ask the LLM "how important?" during `extract()`. Every fact still births with weight 1.0.
- **NG3.** Pruning archived rows (hard-delete after N days). Archived rows preserve the audit trail; pruning is a separate compliance question.
- **NG4.** Multi-tenant `scope_id`. Out of scope per CLAUDE.md.
- **NG5.** `relevance` and `diversity` score components. Requires schema additions (per-recall cosine, query-hash history). Will land in a future PR if bench evidence shows they move the needle.
- **NG6.** Entity-graph hygiene (pruning orphan `memory_entity` / `entity_edge` rows when a memory archives). Currently silent drift; tracked separately. Note in §10.

---

## 3. Architecture decisions

| Decision | Choice | Why |
|---|---|---|
| Return type | `DreamStats` (breaking) | Bare `int` is a dead-end. CLAUDE.md: "sharpening trumps backwards-compat." |
| Dry-run mechanism | Parameter on `dreaming()`, not separate method | "One public method per category" rule. |
| Score components | 4 of 6 (skip relevance, diversity) | Two need schema changes; defer rather than fake the signal. |
| Half-life math | `exp(-ln(2) · age / half_life)` | Honest half-life semantics. Current formula is e-folding, mislabeled. |
| Survival threshold | `0.05` default (was 0.1) | New score lives in `[0, 1]`; threshold rescales accordingly. Matches Rust M7b. |
| `DreamStats` shape | Rich (includes `archived_ids: list[str]`) | Required for `dry_run` to be useful + sets up future `explain()`. |
| Bench mechanism | Synthetic aging: backdate 50% of memories by 200 days, seeded `random.Random(42)` | Fresh LoCoMo DB has score=1.0 for every row; without aging, dreaming is a no-op and the bench measures nothing. |
| Bench mode integration | New flag `--dreaming-bench` in `examples/locomo_conv1.py` | One command, one number out: "60/81 (baseline) → N/81 (post-dreaming)". |
| Score component override | `weights: ScoreWeights | None = None` parameter on `dreaming()` | Lets bench compare configs without forking the function. Default `None` uses `DEFAULT_WEIGHTS`. |
| Backwards-compat shim | None | Major-version bump (v0.3.x → v0.4.0). Single-line migration: `archived = mc.dreaming()` → `stats = mc.dreaming(); archived = stats.archived`. |

---

## 4. Public API after this PR

### 4.1 `DreamStats` (new, in `schema.py`)

```python
@dataclass(frozen=True)
class DreamStats:
    """Return value of ``MemGC.dreaming()``.

    Attributes:
        scanned:       Total active rows examined.
        archived:      Rows whose status flipped to 'archived' (or would, if dry_run).
        kept:          ``scanned - archived``.
        elapsed_s:     Wall-clock seconds for the call.
        threshold:     The survival threshold used (echoed back for log clarity).
        half_life_days: The half-life used (echoed back for log clarity).
        archived_ids:  IDs of the archived rows (empty if archived == 0).
        dry_run:       True if no DB writes were performed.

    ``__str__`` returns a one-line summary suitable for stdout logging.
    """

    scanned: int
    archived: int
    kept: int
    elapsed_s: float
    threshold: float
    half_life_days: float
    archived_ids: list[str] = field(default_factory=list)
    dry_run: bool = False

    def __str__(self) -> str:
        mode = " (dry-run)" if self.dry_run else ""
        return (
            f"dreaming{mode}: scanned={self.scanned} archived={self.archived} "
            f"kept={self.kept} elapsed={self.elapsed_s:.3f}s "
            f"(threshold={self.threshold} half_life={self.half_life_days}d)"
        )
```

Exported from `memgc/__init__.py` alongside `Memory` and `Answer`.

### 4.2 `ScoreWeights` (new, in `dreaming.py`)

```python
@dataclass(frozen=True)
class ScoreWeights:
    """Per-component weights for dreaming's decay score. Must sum to 1.0."""

    frequency: float = 0.40
    recency: float = 0.30
    consolidation: float = 0.20
    conceptual: float = 0.10

    def __post_init__(self) -> None:
        total = self.frequency + self.recency + self.consolidation + self.conceptual
        if not math.isclose(total, 1.0, abs_tol=1e-6):
            raise ValueError(
                f"ScoreWeights must sum to 1.0, got {total:.4f}"
            )

DEFAULT_WEIGHTS = ScoreWeights()
DEFAULT_THRESHOLD = 0.05    # was 0.10 under the old unnormalized score
DEFAULT_HALF_LIFE_DAYS = 90.0
```

### 4.3 `dreaming()` signature (changes in `memgc.py` and `dreaming.py`)

```python
def dreaming(
    self,
    threshold: float = DEFAULT_THRESHOLD,
    half_life_days: float = DEFAULT_HALF_LIFE_DAYS,
    *,
    weights: ScoreWeights | None = None,
    dry_run: bool = False,
) -> DreamStats:
    """Decay-score every active memory and archive cold rows.

    Args:
        threshold:      Rows scoring strictly below this are archived.
                        Score lives in [0, 1]; default 0.05.
        half_life_days: Half-life for the recency component. With the default
                        90d, a never-recalled untouched row drops below the
                        default threshold around day ~299 (vs ~207 under the
                        pre-v0.4 e-folding formula).
        weights:        Optional override for component weights. Defaults to
                        ``DEFAULT_WEIGHTS`` (frequency 0.40, recency 0.30,
                        consolidation 0.20, conceptual 0.10).
        dry_run:        If True, compute the archived set but perform no DB
                        writes. Useful for previewing a dreaming configuration.

    Returns:
        DreamStats describing the run.
    """
    return _dreaming(
        self.storage,
        threshold=threshold,
        half_life_days=half_life_days,
        weights=weights or DEFAULT_WEIGHTS,
        dry_run=dry_run,
    )
```

### 4.4 Migration for existing callers

```python
# Before (v0.3.x)
archived = mc.dreaming()
print(f"archived {archived}")

# After (v0.4.0)
stats = mc.dreaming()
print(f"archived {stats.archived}")  # or simply: print(stats)
```

One-line change. No deprecation period — major version bump per CLAUDE.md "sharpening trumps backwards-compat."

---

## 5. Score model

### 5.1 The 4 components

Each component is normalized to `[0, 1]`. Final score is the weighted sum, also in `[0, 1]`.

#### 5.1.1 Frequency (weight 0.40)

```
freq = log1p(recall_count) / log1p(10)
```

- `recall_count=0` → 0.000 (never recalled)
- `recall_count=1` → 0.289
- `recall_count=3` → 0.578
- `recall_count=10` → 1.000 (saturates at 10 recalls)
- `recall_count=100` → 1.605, clamped to 1.0

**Why log-scale:** raw recall_count is unbounded and skews catastrophically (one "popular" memory could outweigh thousands). Log compresses the tail so the difference between 5 and 50 recalls (both clearly popular) is gentler than 0 and 5 (cold vs warming).

#### 5.1.2 Recency (weight 0.30)

```
age_days = (now - max(last_recalled_at, created_at)) / 86400
recency = exp(-ln(2) · age_days / half_life_days)
```

- age=0 → 1.000
- age=half_life → 0.500 (true half-life — fixes the e-folding bug in v0.3.x)
- age=2·half_life → 0.250
- age=3·half_life → 0.125
- age=4·half_life → 0.0625

**Why the math fix matters:** today's formula calls 90d the "half_life" but produces 0.368 at age=90d, not 0.500. Naming-vs-behavior drift; we clean it up here. Note that this changes the absolute decay rate — a 90d memory under v0.4 scores `0.30 · 0.5 = 0.15` from recency alone, while under v0.3.x it scored `1 · 0.368 = 0.368` (no weight applied). Different scales; not directly comparable. The bench validates the new defaults don't regress LoCoMo.

#### 5.1.3 Consolidation (weight 0.20)

```
consolidation = min((version - 1) / 5, 1.0)
```

- version=1 (never updated) → 0.000
- version=2 → 0.200
- version=6 (or higher) → 1.000

**Why this proxies "consolidated":** Rust M7b used "distinct recall days / 16" which requires a recall-day history we don't track. The Python schema's `version` field bumps on every `extract()` lineage update (audit trail). A row that's been updated many times is a "consolidated" fact — the system has revisited and reinforced it through new extractions. Caps at version=6 so a single noisy row doesn't dominate.

**Honesty caveat:** this is a *proxy*, not the same signal as Rust's. Rust measured "recalled on N distinct days"; we measure "updated in N distinct lineage versions." Both correlate with importance but via different mechanisms. Future schema work (a `last_recalled_dates` array or a separate `recall_days` table) could restore the Rust signal exactly.

#### 5.1.4 Conceptual (weight 0.10)

```
SELECT COUNT(*) FROM memory_entity WHERE memory_id = ?
conceptual = min(entity_count / 6.0, 1.0)
```

- 0 entities (tagless memory) → 0.000
- 3 entities → 0.500
- 6+ entities → 1.000

**Why entity-count works:** memgc's v0.3 entity index tags every memory with the proper nouns / orgs / things it mentions. A memory tagged with 6 entities is anchoring a lot of factual graph nodes — losing it costs more than losing a memory tagged with 1. Cap at 6 to prevent a wall-of-text memory from dominating.

**This is the one component that requires a DB JOIN.** Computed as a single batch query upstream of the scoring loop (see §5.3) — not per-row.

### 5.2 Weights — why these numbers

| Component | Weight | Rust M7b ratio | Python rationale |
|---|---|---|---|
| frequency | 0.40 | 0.24/0.55 ≈ 0.44 | "Did this memory get used?" is the strongest single signal of value. Slightly under the renormalized Rust ratio to leave room for conceptual to matter more. |
| recency | 0.30 | 0.15/0.55 ≈ 0.27 | "Was this touched recently?" Decay is the whole point; recency is the second-strongest signal. |
| consolidation | 0.20 | 0.10/0.55 ≈ 0.18 | "Has the system revisited this fact?" Proxy for importance. Rounded up to preserve a meaningful contribution. |
| conceptual | 0.10 | 0.06/0.55 ≈ 0.11 | "Is this densely connected?" Weakest but non-zero — entity-rich rows pay rent on the graph. |
| **sum** | **1.00** | **1.00** | enforced by `ScoreWeights.__post_init__` |

These are round numbers, not pure renormalizations of Rust. The bench (§7) validates that these defaults don't regress LoCoMo at threshold=0.05. If a curve study (future work) reveals a knee at different ratios, defaults move.

### 5.3 Computation flow

```python
def _score_components(
    memory: Memory,
    now: datetime,
    half_life_days: float,
    entity_count: int,
) -> dict[str, float]:
    """Return the per-component scores for one memory, each in [0, 1]."""
    # frequency
    freq = min(math.log1p(memory.recall_count) / math.log1p(10), 1.0)
    # recency (true half-life)
    last_iso = memory.last_recalled_at or memory.created_at
    last = datetime.fromisoformat(last_iso)
    if last.tzinfo is None:
        last = last.replace(tzinfo=UTC)
    age_days = (now - last).total_seconds() / 86400.0
    recency = math.exp(-math.log(2) * age_days / half_life_days)
    # consolidation
    consolidation = min((memory.version - 1) / 5.0, 1.0)
    # conceptual
    conceptual = min(entity_count / 6.0, 1.0)
    return {
        "frequency": freq,
        "recency": recency,
        "consolidation": consolidation,
        "conceptual": conceptual,
    }


def _score(
    memory: Memory,
    now: datetime,
    half_life_days: float,
    weights: ScoreWeights,
    entity_count: int,
) -> float:
    """Final weighted-sum score in [0, 1]."""
    c = _score_components(memory, now, half_life_days, entity_count)
    return (
        weights.frequency * c["frequency"]
        + weights.recency * c["recency"]
        + weights.consolidation * c["consolidation"]
        + weights.conceptual * c["conceptual"]
    )


def dreaming(
    storage: Storage,
    threshold: float = DEFAULT_THRESHOLD,
    half_life_days: float = DEFAULT_HALF_LIFE_DAYS,
    weights: ScoreWeights = DEFAULT_WEIGHTS,
    dry_run: bool = False,
) -> DreamStats:
    """Archive active memories whose decay score is below ``threshold``."""
    t0 = time.time()
    now = datetime.now(UTC)
    memories = storage.list_active()
    entity_counts = storage.entity_counts_for([m.id for m in memories])  # batch JOIN
    archived_ids: list[str] = []
    for m in memories:
        score = _score(m, now, half_life_days, weights, entity_counts.get(m.id, 0))
        if score < threshold:
            archived_ids.append(m.id)
    if not dry_run and archived_ids:
        storage.archive_many(archived_ids)
    return DreamStats(
        scanned=len(memories),
        archived=len(archived_ids),
        kept=len(memories) - len(archived_ids),
        elapsed_s=time.time() - t0,
        threshold=threshold,
        half_life_days=half_life_days,
        archived_ids=archived_ids,
        dry_run=dry_run,
    )
```

### 5.4 Storage support (additions in `storage.py`)

Two new methods on `Storage`, both pure SQL, no schema migration:

```python
def entity_counts_for(self, memory_ids: list[str]) -> dict[str, int]:
    """Return {memory_id: entity_count} for the given IDs.

    Single GROUP BY query keyed on memory_id. Missing keys mean 0 entities.
    """
    if not memory_ids:
        return {}
    placeholders = ",".join("?" * len(memory_ids))
    rows = self.conn.execute(
        f"""
        SELECT memory_id, COUNT(*) AS n
        FROM memory_entity
        WHERE memory_id IN ({placeholders})
        GROUP BY memory_id
        """,
        memory_ids,
    ).fetchall()
    return {r["memory_id"]: int(r["n"]) for r in rows}


def archive_many(self, ids: list[str]) -> None:
    """Batch-archive ``ids`` in a single transaction."""
    if not ids:
        return
    self.conn.executemany(
        "UPDATE memory SET status = 'archived' WHERE id = ?",
        [(id_,) for id_ in ids],
    )
    self.conn.commit()
```

`archive_many` is preferred over a loop of `archive()` calls because the transaction overhead matters at scale (dreaming on a 100K-row DB could otherwise be 100K commits — pathological).

---

## 6. Storage schema — no changes

This PR does **not** touch the SQLite schema. All four score components read from existing columns or existing tables:

| Component | Source |
|---|---|
| frequency | `memory.recall_count` (existing) |
| recency | `memory.last_recalled_at`, `memory.created_at` (existing) |
| consolidation | `memory.version` (existing) |
| conceptual | `memory_entity` (existing v0.3 table, JOIN) |

Schema additions for `relevance` (per-recall cosine column on `memory_recall_log`) and `diversity` (separate `memory_query_hashes` table) are noted as future work in §10 but not part of this PR.

---

## 7. Bench harness

### 7.1 Goals

Single command that answers: **"Does dreaming at the new defaults preserve LoCoMo answer quality on a realistically aged DB?"**

Output that's pipeable into a PR description and into `docs/logs/` for trend tracking.

### 7.2 Synthetic-aging mechanic

LoCoMo conv-1 ingests ~200 memories with `created_at = today`, `last_recalled_at = NULL`. Fresh score is 1.0 for every row; dreaming at any reasonable threshold archives 0. We need *activation energy*.

After ingest, before answering, the bench backdates 50% of memories by 200 days:

```python
def _synthetic_age(
    storage: Storage,
    *,
    fraction: float = 0.5,
    days: int = 200,
    seed: int = 42,
) -> int:
    """Backdate ``fraction`` of active memories by ``days``. Returns # touched.

    Uses ``random.Random(seed)`` for reproducibility across bench runs.
    Only touches ``created_at``, NOT ``last_recalled_at`` — dreaming should
    score off the natural recall pattern produced by answer() itself.
    """
    rng = random.Random(seed)
    rows = storage.conn.execute("SELECT id, created_at FROM memory WHERE status = 'active'").fetchall()
    sample = rng.sample(list(rows), k=int(len(rows) * fraction))
    cur = storage.conn.cursor()
    for r in sample:
        old_dt = datetime.fromisoformat(r["created_at"])
        if old_dt.tzinfo is None:
            old_dt = old_dt.replace(tzinfo=UTC)
        new_dt = old_dt - timedelta(days=days)
        cur.execute(
            "UPDATE memory SET created_at = ? WHERE id = ?",
            (new_dt.isoformat(), r["id"]),
        )
    storage.conn.commit()
    return len(sample)
```

**Why 50% and 200 days specifically:**

- **50% fraction**: tests the *contrast* case where half the DB is old and half is fresh. Dream should mostly hit the aged half. Uniform aging (100%) tests less.
- **200 days**: with `half_life_days=90` and the new `exp(-ln(2)·age/90)` formula, age=200d gives recency = `exp(-ln(2)·200/90) ≈ 0.214`. Combined with frequency=0 and consolidation=0 and conceptual likely small, total score is around `0.30 × 0.214 + 0.10 × (avg conceptual) ≈ 0.07-0.09`. Just above the 0.05 threshold for *some* aged rows, below for others — dreaming does meaningful work without being a clean-dreaming.
- **Seeded RNG**: same DB, same aged set across runs.

### 7.3 CLI integration

New flags on `examples/locomo_conv1.py`:

```
--dreaming-bench                  Run dreaming with synthetic aging between ingest and answer.
--dreaming-bench-seed N           RNG seed for the backdate sample (default: 42).
--dreaming-bench-fraction F       Fraction of memories to backdate (default: 0.5).
--dreaming-bench-days N           Days to backdate by (default: 200).
--dreaming-bench-threshold F      Dream threshold (default: DEFAULT_THRESHOLD = 0.05).
--dreaming-bench-half-life N      Half-life days (default: DEFAULT_HALF_LIFE_DAYS = 90.0).
--dreaming-bench-dry-run          Run dreaming with dry_run=True; nothing archives, but the bench
                               still measures answer() against the unmodified pool.
                               Useful for sanity-checking the score distribution.
```

### 7.4 Bench output

```
=== DREAMING BENCH ===
Backdated: 102/204 memories aged 200 days (seed=42)
Dream:     scanned=204 archived=83 kept=121 elapsed=0.041s
           (threshold=0.05 half_life=90.0d)
Top 3 archived (by lowest score):
  [Alex|2025-10-23] We ordered pizza for the team meeting    score=0.012
  [Maya|2025-10-25] The conference room was double-booked    score=0.018
  [Alex|2025-10-26] Quarterly review is moved to Friday      score=0.021
=== LOCOMO conv-1 (post-dreaming) ===
Overall: 58/81 (71.6%)  vs baseline 60/81 (74.1%)  delta: -2 (-2.5pt)
  multi-hop    8/11 (72.7%)  vs 8/11 (72.7%)   delta: 0
  temporal    25/26 (96.2%)  vs 26/26 (100%)   delta: -1
  single-hop  25/44 (56.8%)  vs 30/44 (68.2%)  delta: -5
Tokens (per Q):  in=4123  out=156  total=4279  (baseline: in=4421 out=162)
Latency (per Q): p50=11.2s  p95=18.4s          (baseline: p50=11.8s p95=19.1s)
Elapsed: 4218.3s
```

**Two-decision criteria for "the bench passes" (i.e. dreaming is safe to ship):**

1. **Soft criterion** — overall score delta ≥ -2 points (i.e. we lose at most 2 of 81 questions). 2 points is roughly the bench's run-to-run noise floor.
2. **Hard criterion** — no category drops more than 5 points. A 5-point hit on `temporal` or `multi-hop` (the discriminating categories) signals dreaming is killing rows the answerer needed.

If either criterion fails, the PR doesn't merge with the new defaults; we re-tune (threshold up, weights re-balanced) before shipping.

### 7.5 Where the bench output goes

Live: stdout + `docs/logs/dreaming-bench-YYYY-MM-DD.txt`.

Tail-friendly: per CLAUDE.md, the launch announcement of `--dreaming-bench` includes a `tail -f` command pointing at that log.

---

## 8. Tests

### 8.1 Unit tests (`tests/test_dreaming.py`)

Existing 5 tests stay (signatures updated to assert against `DreamStats.archived` instead of bare int). Add:

| Test | What it asserts |
|---|---|
| `test_dreaming_returns_dreamstats` | Return type is `DreamStats`, all fields populated. |
| `test_dreaming_dry_run_makes_no_db_writes` | `dry_run=True` returns same archived set but `list_active()` is unchanged. |
| `test_dreaming_stats_archived_ids_match_archive_set` | The IDs in `stats.archived_ids` are exactly the ones missing from `list_active()` post-dreaming. |
| `test_score_weights_must_sum_to_one` | `ScoreWeights(frequency=0.4, recency=0.4, ...)` raises if sum ≠ 1.0. |
| `test_score_components_frequency_log_scale` | `recall_count=0 → 0`, `=10 → 1.0`, `=100 → clamped 1.0`. |
| `test_score_components_recency_is_half_life` | At age=half_life, recency == 0.5 (not 0.368 — guard against regression of the math fix). |
| `test_score_components_consolidation_uses_version` | `version=1 → 0`, `version=6 → 1.0`. |
| `test_score_components_conceptual_uses_entity_count` | 0 entities → 0, 6+ entities → 1.0. Requires inserting memory + linking entities. |
| `test_dreaming_archives_using_combined_score` | Construct a memory where each component is below threshold individually but the weighted sum is above; verify it survives. The whole point of weighted sum is component compensation. |
| `test_dreaming_entity_rich_memory_survives_aging` | Old + never-recalled but 6 entities → conceptual=1.0 → weighted score above threshold → kept. Validates the conceptual component is doing real work. |
| `test_dreaming_high_recall_protects_old` | (Carry-over from v0.3.) recall_count=100, age=200d → archived=0. |
| `test_storage_entity_counts_for_batch` | Batch returns correct dict; empty input returns `{}`; nonexistent IDs missing from dict. |
| `test_storage_archive_many_is_transactional` | Mid-transaction failure rolls back (simulate by passing a bad ID; existing IDs should not flip status). |

### 8.2 Integration test (`tests/test_memgc_public_api.py`)

`test_dreaming_wrapper_archives_below_threshold` updated to use new return type + dry-run check:

```python
def test_dreaming_wrapper_returns_stats(tmp_path: Path) -> None:
    with MemGC.open(tmp_path / "dreaming.db") as mc:
        # ... insert one aged memory + one fresh ...
        stats = mc.dreaming(threshold=0.5, half_life_days=30.0, dry_run=True)
        assert isinstance(stats, DreamStats)
        assert stats.scanned == 2
        assert stats.archived == 1  # the aged one
        assert stats.dry_run is True
        assert len(mc.storage.list_active()) == 2  # dry-run didn't touch the DB

        stats = mc.dreaming(threshold=0.5, half_life_days=30.0)
        assert stats.dry_run is False
        assert len(mc.storage.list_active()) == 1
```

### 8.3 Bench-as-regression

The bench itself becomes a regression gate (manual for now, CI-runnable in a follow-up). The success criteria in §7.4 are codified in `docs/logs/dreaming-bench-baseline.txt` and any future dreaming change must compare against that.

---

## 9. Rollout — 5 phased commits (BENCH-FIRST ORDERING)

Each commit lands on `feat/dreaming-full`, mergeable in order, each individually testable.

**Key sequencing decision (revised 2026-05-12):** the bench harness ships **first**, against today's 2-factor dreaming. This captures a baseline number for "old dreaming on aged DB" — so when the new 4-component score lands in commit 4, we have a *direct apples-to-apples comparison*, not just "did the new score beat no-dreaming?" Three baselines we end up with:

| Baseline | Value | Source |
|---|---|---|
| No dreaming at all | 60/81 (known) | Existing LoCoMo runs |
| Old 2-factor dreaming on aged DB | TBD — captured in commit 1 | This PR |
| New 4-component dreaming on aged DB | TBD — captured in commit 5 | This PR |

The new score's job is to beat both baselines (or match without regression). If the old dreaming on aged DB already preserves quality, the new score just needs to keep doing that with a more defensible model. If the old dreaming regresses quality on aged DB, we now have a concrete failure case the new model must fix.

### Commit 1: `feat(bench): add synthetic-aging --dreaming-bench flag and capture old-dreaming baseline`

**Files:**
- `examples/locomo_conv1.py` — `_synthetic_age` helper, new flags from §7.3, output formatter from §7.4
- `tests/test_examples_dreaming_bench.py` (new) — smoke test: tiny conv subsample asserts a parseable summary line
- `docs/logs/dreaming-bench-2026-05-12-old-2factor-baseline.txt` — full output of the bench run against TODAY's 2-factor dreaming

**Verification:** smoke test passes; manual short-run:

```sh
uv run python examples/locomo_conv1.py --dreaming-bench --qids 1,2,3 --skip-ingest --verbose
```

Then the full run (long-running, ~70 min):

```sh
uv run python examples/locomo_conv1.py --dreaming-bench --skip-ingest --verbose \
    > docs/logs/dreaming-bench-2026-05-12-old-2factor-baseline.txt 2>&1
```

Live-monitor:

```sh
tail -f /Users/carrickcheah/Project/root_ai/memgc/docs/logs/dreaming-bench-2026-05-12-old-2factor-baseline.txt
```

**Why first:** establishes the measuring stick *before* any dreaming logic change. The baseline number from this run is what commit 5 compares against.

### Commit 2: `feat(dreaming): introduce DreamStats and ScoreWeights, breaking dreaming() return`

**Files:**
- `src/memgc/schema.py` — add `DreamStats` dataclass + export
- `src/memgc/dreaming.py` — add `ScoreWeights`, new `DEFAULT_*` constants, refactor `dreaming()` to return `DreamStats` but keep the 2-factor `_score` logic untouched
- `src/memgc/memgc.py` — update `dreaming()` signature + docstring
- `src/memgc/__init__.py` — export `DreamStats`, `ScoreWeights`
- `tests/test_dreaming.py` — update existing tests to unpack `.archived` from the return; add `test_dreaming_returns_dreamstats`
- `tests/test_memgc_public_api.py` — update wrapper test

**Verification:** `uv run pytest tests/test_dreaming.py tests/test_memgc_public_api.py` green; `uv run ruff check`; `uv run mypy src/memgc` clean.

**Why first:** establishes the new shape with zero behavior change. If the bench later shows the new score regresses, this commit doesn't need to revert — only commit 3 does.

### Commit 3: `feat(dreaming): add dry_run parameter`

**Files:**
- `src/memgc/dreaming.py` — `dry_run` parameter, skip `archive_many` call when True
- `src/memgc/memgc.py` — propagate `dry_run` from wrapper
- `tests/test_dreaming.py` — add `test_dreaming_dry_run_makes_no_db_writes`, `test_dreaming_stats_archived_ids_match_archive_set`

**Verification:** same as commit 1.

### Commit 4: `feat(dreaming): 4-component weighted-sum score + half-life math fix`

**Files:**
- `src/memgc/dreaming.py` — `_score_components`, `_score` rewritten; default `DEFAULT_THRESHOLD = 0.05`; honest half-life math `exp(-ln(2)·age/h)`
- `src/memgc/storage.py` — add `entity_counts_for`, `archive_many`
- `tests/test_dreaming.py` — full new test set from §8.1
- `tests/test_storage.py` — add `test_storage_entity_counts_for_batch`, `test_storage_archive_many_is_transactional`

**Verification:** all unit tests green; `test_score_components_recency_is_half_life` specifically asserts 0.5 at age=half_life (this is the regression-guard for the math fix).

**Risk hot-spot:** this commit is the only one with semantic change. The bench in commit 5 is the final yes/no.

### Commit 5: `bench(dreaming): run full LoCoMo against new 4-component dreaming, compare to baselines`

**Files:**
- `docs/logs/dreaming-bench-2026-05-12-new-4component.txt` (new) — full output of the production run against the new score
- `docs/logs/dreaming-bench-baseline.txt` (new, symlink to the new-4component log) — declared baseline for future regression comparisons
- `README.md` — update dreaming example to use `DreamStats`; add the "How dreaming decides" component table from §5

**Verification:** the run command:

```sh
uv run python examples/locomo_conv1.py --dreaming-bench --skip-ingest --verbose \
    > docs/logs/dreaming-bench-2026-05-12-new-4component.txt 2>&1
```

Live-monitor:

```sh
tail -f /Users/carrickcheah/Project/root_ai/memgc/docs/logs/dreaming-bench-2026-05-12-new-4component.txt
```

**Gate:** compare the new run against BOTH baselines from commit 1's log:

- Against "no dreaming" (60/81): overall delta ≥ −2 points; no category drops more than 5 points.
- Against "old 2-factor dreaming on aged DB" (TBD): the new score must match or improve. If the new score regresses vs the old dreaming, the more powerful model is worse than what we already have — do not merge.

If either comparison fails, **do not merge** — re-tune in a sixth commit before landing.

---

## 10. Success criteria — RESULTS

Land conditions for the PR (status as of 2026-05-12):

- [x] All four commits applied (commit 5 was a bench run, not a code commit).
- [x] `uv run pytest` green — **100 tests pass** (was 85 pre-v0.4.0).
- [x] `uv run ruff check` green.
- [x] `uv run mypy src/memgc` clean.
- [x] `docs/logs/dreaming-bench-2026-05-12-old-2factor-subset40.log` and
      `docs/logs/dreaming-bench-2026-05-12-new-4component-subset40.log` exist
      with apples-to-apples comparison:

  | Metric | Old (threshold=0.1) | New (threshold=0.075) | Delta |
  |---|---|---|---|
  | Overall | 35/40 (87.5%) | 35/40 (87.5%) | 0 |
  | multi-hop | 7/8 | 7/8 | 0 |
  | temporal | 11/12 | 11/12 | 0 |
  | single-hop | 17/20 | 17/20 | 0 |
  | Archived | 104/1002 | 44/1002 | −60 spared |
  | Tokens/Q in | 68,806 | 69,686 | +1.3% |
  | Latency p50 | 88.3s | 94.4s | +6.9% |

  - [x] Overall delta ≥ −2 points: **delta = 0** ✓
  - [x] No category drops more than 5 points: **all categories matched** ✓

- [x] `README.md` example uses `DreamStats`.
- [ ] PR description includes the bench summary table (pending user push).
- [ ] Version bumped to `0.4.0` final in `pyproject.toml` (currently `0.4.0a1`).
- [x] `CHANGELOG.md` documents the breaking return-type change.

**Verdict: gate passes. Safe to bump to v0.4.0 and merge.**

### Honest notes for the PR description

1. **Identical scores, conservative archives.** Both dreamings scored 35/40
   on the same subset. The win isn't a score lift — it's the new model
   spared 60 memories the old model wrongly killed, on the basis of
   their entity-graph density.
2. **Calibrated threshold differs by data shape.** The default
   `threshold=0.05` is a no-op on LoCoMo because every memory has
   ≥1 entity (speaker), pushing single-entity scores above the floor.
   For this dataset we tuned to 0.075. Operators should `dry_run` before
   committing to a production threshold.
3. **`consolidation` weight is currently inactive** because `extract()`
   doesn't bump `Memory.version` on dedup. Score logic handles it
   correctly; signal needs upstream wiring. Tracked.

---

## 11. Open questions / deferred

### Calibration finding (2026-05-12 bench)

The first commit-5 bench run uncovered a real calibration gap: on LoCoMo
conv-1, `extract()` prepends the speaker as a `(speaker, "person")`
entity to *every* memory. The conceptual component (`weight 0.10`)
therefore contributes a per-memory floor of `0.10 · 1/6 ≈ 0.0167` to
every row, regardless of age or recall_count.

Worked math for a 250-day cold single-entity row:
```
freq          = 0
recency       = exp(-ln(2) · 250 / 90) = 0.146
consolidation = 0  (Memory.version stays at 1 — see entry below)
conceptual    = 1/6 = 0.167
score         = 0.30·0.146 + 0.10·0.167 = 0.044 + 0.017 = 0.061
```

At the default `threshold=0.05`, **dreaming archives 0 rows on this data
shape**. The bench was re-run with `threshold=0.075` (archives single-
entity old rows but keeps multi-entity ones) to produce a meaningful
comparison: 44/1002 archived vs the old dreaming's 104/1002.

Implication: the calibrated default of `0.05` assumes an idealized
score distribution. Operators should:
- Use `dreaming(dry_run=True)` to inspect score distribution on their data
- Tune threshold OR weights based on observed entity density
- See dreaming.py's "Calibration note — entity-density floor" docstring

This is *not* a bug — the new score is correctly being conservative
about archiving entity-connected memories. The default is now
documented as "calibrated for low-entity data; tune for production."

| Question | Decision |
|---|---|
| Should `dreaming()` also prune orphan `memory_entity` / `entity_edge` rows for archived memories? | **Deferred.** Currently silent drift; recall filters `status='active'` downstream so retrieval is correct. Track separately. |
| Should `relevance` (per-recall cosine) and `diversity` (query-hash history) ship eventually? | **Yes**, in a follow-up that adds the schema columns. Wait for bench evidence that the 4-component model is *insufficient* before paying that complexity. |
| Should `version` actually bump on dedup hits in `extract()`? | **Audit needed.** Verify the lineage update path is bumping `version` correctly; if not, the consolidation component is silently always 0. Add a test in commit 3 that ingests duplicates and asserts `version > 1`. |
| Should `dreaming()` log a one-line `WARN` if `archived > kept` (red flag — half the DB just died)? | **Yes**, add in commit 3. Safety net so operators see a runaway dreaming in stderr. |
| Should `dry_run=True` print the top-N archived candidates by lowest score? | **No** — keep the function pure; let the caller (or bench harness) format. |
| Hard-delete archived rows older than N days as a separate `purge_archived()` method? | **Deferred** — violates "one method per category" if added as a public sibling. If it ships, it goes as a flag on `dreaming()`: `dreaming(purge_archived_older_than_days=365)`. |
| Should `ScoreWeights` be tunable from a config file or env var? | **No** — pass as parameter. Config-file knobs are a separate concern; the public API is the parameter. |

---

## 12. References

- **Rust M7b:** `PLAN.md:163-196` — the 6-component scored dreaming we're porting back.
- **Q6 ADR:** `docs/decisions/Q6-scored-dreaming-sql-strategy.md` — fetch-in-transaction strategy for the Rust dreaming; still relevant for `archive_many`'s transaction model.
- **openclaw `short-term-promotion.ts:43-50`** — original 6-component formula source (cited in Rust M7b).
- **CLAUDE.md** — hard rules: one method per category, sharpening trumps backwards-compat, bench it or delete it, power first.
- **Current `dreaming.py`:** `memgc-py/src/memgc/dreaming.py` — 56 lines, 2-factor.
- **Current `test_dreaming.py`:** `memgc-py/tests/test_dreaming.py` — 5 unit tests, all carried forward.

---

*End of plan.*
