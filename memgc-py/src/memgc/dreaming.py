"""Decay-based GC pass — 4-component weighted-sum scored dreaming.

Score every active memory and archive those whose weighted score has
fallen below a threshold. No LLM calls, no embeddings — pure DB read +
batched write.

Score model (v0.4.0 — commit 4 of dreaming-full rollout, port of Rust M7b):

    score = w_freq · frequency
          + w_rec  · recency
          + w_cons · consolidation
          + w_conc · conceptual

where each component is normalized to ``[0, 1]`` and the weights
(``ScoreWeights``) sum to 1.0, so the final score also lives in ``[0, 1]``.

Components:
  - frequency:     ``log1p(recall_count) / log1p(10)``
                   Saturates at recall_count=10. Compresses the tail so a
                   "popular" memory doesn't dominate.
  - recency:       ``exp(-ln(2) · age_days / half_life_days)``
                   True half-life math: at age=half_life, recency=0.5.
                   ``age_days`` is the time since ``last_recalled_at``
                   (or ``created_at`` if never recalled).
  - consolidation: ``min((version - 1) / 5, 1.0)``
                   Proxy for "the system has revisited this fact." A row
                   that's been updated through lineage chain (version bumps)
                   is more anchored than a never-revisited one. Caps at
                   version=6.
  - conceptual:    ``min(entity_count / 6, 1.0)``
                   How densely the memory connects to the v0.3 entity
                   graph. An entity-rich memory is anchoring a lot of
                   factual graph nodes.

Default weights (frequency 0.40, recency 0.30, consolidation 0.20,
conceptual 0.10) re-balance the Rust M7b ratios to fit the 4-component
subset (relevance and diversity are deferred — they require schema
additions for per-recall cosine and query-hash history).

Default threshold of ``0.05`` (down from v0.3.x ``0.10``) reflects that
the score now lives in [0, 1]. A row scoring strictly below threshold is
archived; rows at exactly threshold survive.

Calibration note — entity-density floor
---------------------------------------
The conceptual component sets a per-memory floor of ``weight_conc · 1/6 ·
entity_count``. On data shapes where every memory has at least one entity
(e.g. memgc's ``extract()`` prepends the speaker as a person-entity to
every row), the floor is at least ``0.10 · 0.167 = 0.0167``. Add the
weighted recency at age N: e.g. age=250d → ``0.30 · 0.146 ≈ 0.044``, so a
1-entity 250d cold row scores ``~0.061`` — *above* the default 0.05
threshold. **At the calibrated default, dreaming on such data archives 0.**

Two operator levers:
  - Lower threshold via ``dreaming(threshold=...)``: e.g. 0.075 archives
    single-entity old rows but keeps multi-entity ones.
  - Tune weights via ``dreaming(weights=ScoreWeights(...))``: e.g. lower
    ``conceptual=0.05`` halves the entity floor.

Use ``dreaming(..., dry_run=True)`` first to inspect the score distribution
on your data before committing to a threshold.
"""

from __future__ import annotations

import math
import time
from dataclasses import dataclass
from datetime import UTC, datetime

from .schema import DreamStats, Memory
from .storage import Storage

DEFAULT_HALF_LIFE_DAYS = 90.0
# v0.4.0: dropped from 0.10 to 0.05 because the new score lives in [0, 1]
# rather than (0, recall_count+1]. A 207d-old never-recalled row scores
# 0.30 · 0.5 ≈ 0.15 (just from recency) — well above 0.05 — so the new
# threshold is calibrated for the new component math, not directly
# comparable to the v0.3.x value.
DEFAULT_THRESHOLD = 0.05


@dataclass(frozen=True)
class ScoreWeights:
    """Per-component weights for dreaming's decay score. Must sum to 1.0.

    Defaults (v0.4.0):
      - frequency 0.40 — strongest single signal of value
      - recency 0.30   — decay is the point; second-strongest
      - consolidation 0.20 — system-revisit signal (lineage version)
      - conceptual 0.10 — entity-graph density

    Override per-call:
        mc.dreaming(weights=ScoreWeights(recency=0.50, frequency=0.30,
                                      consolidation=0.10, conceptual=0.10))
    """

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

# Frequency saturation point: recall_count at which frequency == 1.0.
_FREQ_SATURATION = 10
# Consolidation saturation point: ``version`` at which consolidation == 1.0
# (version starts at 1; saturation at version=6 means 5 revisits).
_CONS_SATURATION = 5
# Conceptual saturation point: entity_count at which conceptual == 1.0.
_CONC_SATURATION = 6


def _score_components(
    memory: Memory,
    now: datetime,
    half_life_days: float,
    entity_count: int,
) -> dict[str, float]:
    """Compute the four per-component scores in ``[0, 1]`` for ``memory``.

    Pure function. The component dict is also what an eventual
    ``dreaming.explain()`` would return.
    """
    # 1) Frequency — log-scale, saturates at 10 recalls.
    freq = min(math.log1p(memory.recall_count) / math.log1p(_FREQ_SATURATION), 1.0)

    # 2) Recency — true half-life: at age=half_life, recency=0.5.
    last_iso = memory.last_recalled_at or memory.created_at
    last = datetime.fromisoformat(last_iso)
    # v0.3.7 P3: timestamps from legacy DBs may be timezone-naive. Subtracting
    # a naive datetime from `now` (UTC-aware) raises TypeError. Promote
    # naive to UTC before the diff; new rows always store UTC-aware ISO.
    if last.tzinfo is None:
        last = last.replace(tzinfo=UTC)
    age_days = (now - last).total_seconds() / 86400.0
    recency = math.exp(-math.log(2) * age_days / half_life_days)

    # 3) Consolidation — proxy via Memory.version. version=1 is "never
    # revisited" → 0; version=6 (or higher) is fully consolidated → 1.0.
    consolidation = min(max((memory.version - 1) / _CONS_SATURATION, 0.0), 1.0)

    # 4) Conceptual — entity-graph density. 6+ linked entities → 1.0.
    conceptual = min(max(entity_count / _CONC_SATURATION, 0.0), 1.0)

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
    """Final weighted-sum score in ``[0, 1]``."""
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
    *,
    weights: ScoreWeights | None = None,
    dry_run: bool = False,
) -> DreamStats:
    """Archive active memories whose weighted decay score is below ``threshold``.

    v0.4.0 (commit 4 of dreaming-full rollout): replaces the v0.3.x
    2-factor ``(recall_count + 1) · exp(-age/h)`` formula with a 4-component
    weighted-sum model. See module docstring for component details.

    Args:
        threshold:      Rows scoring strictly below this are archived.
                        Default ``0.05`` (down from v0.3.x's ``0.10``) —
                        the score now lives in ``[0, 1]``.
        half_life_days: Half-life for the recency component. True half-life:
                        a row last touched ``half_life_days`` ago contributes
                        ``0.5`` to the recency component (not ``0.368`` as in
                        v0.3.x's e-folding formula).
        weights:        Optional per-component weight override. Defaults to
                        ``ScoreWeights()`` (frequency 0.40 / recency 0.30 /
                        consolidation 0.20 / conceptual 0.10). Must sum to
                        1.0.
        dry_run:        If True, compute the would-be archived set but
                        perform no DB writes.

    Returns:
        DreamStats describing scanned/archived/kept counts, elapsed time,
        the threshold/half_life used, and the archived memory IDs.
    """
    t0 = time.time()
    now = datetime.now(UTC)
    eff_weights = weights or DEFAULT_WEIGHTS
    memories = storage.list_active()
    # Batch JOIN once for the conceptual component — N+1 queries here would
    # turn an O(N) dreaming into O(N) round-trips. One GROUP BY beats a per-row
    # SELECT loop for any N > a handful.
    entity_counts = storage.entity_counts_for([m.id for m in memories])

    archived_ids: list[str] = []
    for memory in memories:
        score = _score(
            memory,
            now,
            half_life_days,
            eff_weights,
            entity_counts.get(memory.id, 0),
        )
        if score < threshold:
            archived_ids.append(memory.id)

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
