"""Six-component weighted-sum decay score for dreaming() v1.0.

Each component normalized to [0, 1]; weighted sum also in [0, 1].

Components:
    1. frequency      log1p(recall_count) / log1p(10)        weight 0.24
    2. relevance      AVG(cosine) from memory_recall_log     weight 0.28
    3. recency        exp(-ln(2) · age / half_life)          weight 0.15
    4. diversity      min(distinct_query_hash / 5, 1.0)      weight 0.14
    5. consolidation  min((version - 1) / 5, 1.0)            weight 0.12
    6. conceptual     min((entity_count - 1) / 5, 1.0)       weight 0.07
                      (speaker excluded — Gap A fix)
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from datetime import UTC, datetime

from ..schema import Memory, RecallSignals

DEFAULT_HALF_LIFE_DAYS = 90.0

# Saturation points
_FREQ_SATURATION = 10
_DIVERSITY_SATURATION = 5
_CONS_SATURATION = 5
_CONC_SATURATION = 5


@dataclass(frozen=True)
class ScoreWeights:
    """Per-component weights for the v1.0 decay score. Must sum to 1.0."""

    frequency: float = 0.24
    relevance: float = 0.28
    recency: float = 0.15
    diversity: float = 0.14
    consolidation: float = 0.12
    conceptual: float = 0.07

    def __post_init__(self) -> None:
        total = (
            self.frequency + self.relevance + self.recency
            + self.diversity + self.consolidation + self.conceptual
        )
        if not math.isclose(total, 1.0, abs_tol=1e-6):
            raise ValueError(f"ScoreWeights must sum to 1.0, got {total:.4f}")


DEFAULT_WEIGHTS = ScoreWeights()


def score_components(
    memory: Memory,
    now: datetime,
    half_life_days: float,
    entity_count: int,
    signals: RecallSignals,
) -> dict[str, float]:
    """Compute the 6 per-component scores in [0, 1] for ``memory``.

    Pure function. The components dict is also what ``mc.explain()`` returns.

    ``entity_count`` includes the speaker; this function subtracts the
    speaker so single-entity (speaker-only) memories score 0 on
    conceptual — closes Gap A from DREAMING_FLOW.md.
    """
    # 1) Frequency — log-scale on recall_count
    freq = min(math.log1p(memory.recall_count) / math.log1p(_FREQ_SATURATION), 1.0)

    # 2) Relevance — average cosine from recall log
    relevance = max(0.0, min(signals.avg_cosine, 1.0))

    # 3) Recency — true half-life math
    last_iso = memory.last_recalled_at or memory.created_at
    last = datetime.fromisoformat(last_iso)
    if last.tzinfo is None:
        last = last.replace(tzinfo=UTC)
    age_days = (now - last).total_seconds() / 86400.0
    recency = math.exp(-math.log(2) * age_days / half_life_days)

    # 4) Query diversity — distinct queries / 5
    diversity = min(signals.distinct_queries / _DIVERSITY_SATURATION, 1.0)

    # 5) Consolidation — (version - 1) / 5
    consolidation = min(max((memory.version - 1) / _CONS_SATURATION, 0.0), 1.0)

    # 6) Conceptual — (entity_count - 1) / 5  (speaker excluded — Gap A)
    non_speaker = max(0, entity_count - 1)
    conceptual = min(non_speaker / _CONC_SATURATION, 1.0)

    return {
        "frequency": freq,
        "relevance": relevance,
        "recency": recency,
        "diversity": diversity,
        "consolidation": consolidation,
        "conceptual": conceptual,
    }


def weighted_score(
    memory: Memory,
    now: datetime,
    half_life_days: float,
    weights: ScoreWeights,
    entity_count: int,
    signals: RecallSignals,
) -> float:
    """Final weighted-sum score in [0, 1]."""
    c = score_components(memory, now, half_life_days, entity_count, signals)
    return (
        weights.frequency * c["frequency"]
        + weights.relevance * c["relevance"]
        + weights.recency * c["recency"]
        + weights.diversity * c["diversity"]
        + weights.consolidation * c["consolidation"]
        + weights.conceptual * c["conceptual"]
    )
