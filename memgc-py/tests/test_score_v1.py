"""6-component score model — Gap A (speaker exclusion) + deferred relevance + diversity."""

from __future__ import annotations

from datetime import UTC, datetime, timedelta

import pytest

from memgc.dream.score import (
    DEFAULT_HALF_LIFE_DAYS,
    DEFAULT_WEIGHTS,
    ScoreWeights,
    score_components,
    weighted_score,
)
from memgc.schema import Memory, RecallSignals


def _now() -> datetime:
    return datetime.now(UTC)


def _aged_iso(days_ago: float) -> str:
    return (_now() - timedelta(days=days_ago)).isoformat()


def test_score_weights_default_sums_to_one() -> None:
    w = ScoreWeights()
    total = (
        w.frequency + w.relevance + w.recency
        + w.diversity + w.consolidation + w.conceptual
    )
    assert total == pytest.approx(1.0)


def test_score_weights_must_sum_to_one() -> None:
    # 1.0 — OK
    ScoreWeights(
        frequency=0.5, relevance=0.5, recency=0.0,
        diversity=0.0, consolidation=0.0, conceptual=0.0,
    )
    # 1.5 — error
    with pytest.raises(ValueError, match=r"must sum to 1\.0"):
        ScoreWeights(
            frequency=0.5, relevance=0.5, recency=0.5,
            diversity=0.0, consolidation=0.0, conceptual=0.0,
        )


def test_score_speaker_only_memory_conceptual_zero() -> None:
    """Gap A fix: a memory tagged ONLY with the speaker scores 0 on conceptual."""
    mem = Memory(text="x", embedding=[0.0])
    c = score_components(
        mem, _now(), 90.0,
        entity_count=1,
        signals=RecallSignals(0.0, 0, 0),
    )
    assert c["conceptual"] == 0.0


def test_score_two_entities_conceptual_one_fifth() -> None:
    """With 2 entities (speaker + 1 real), conceptual = (2-1)/5 = 0.2."""
    mem = Memory(text="x", embedding=[0.0])
    c = score_components(
        mem, _now(), 90.0,
        entity_count=2,
        signals=RecallSignals(0.0, 0, 0),
    )
    assert c["conceptual"] == pytest.approx(0.2, abs=1e-6)


def test_score_six_entities_saturates_conceptual() -> None:
    """6 entities saturates conceptual to 1.0."""
    mem = Memory(text="x", embedding=[0.0])
    c = score_components(
        mem, _now(), 90.0,
        entity_count=6,
        signals=RecallSignals(0.0, 0, 0),
    )
    assert c["conceptual"] == 1.0


def test_score_relevance_is_avg_cosine() -> None:
    """relevance = AVG(cosine) clamped to [0, 1]."""
    mem = Memory(text="x", embedding=[0.0])
    sig = RecallSignals(avg_cosine=0.78, distinct_queries=0, total_hits=5)
    c = score_components(mem, _now(), 90.0, entity_count=1, signals=sig)
    assert c["relevance"] == pytest.approx(0.78)


def test_score_diversity_distinct_queries_div5() -> None:
    """diversity = min(distinct_queries / 5, 1.0)."""
    mem = Memory(text="x", embedding=[0.0])
    sig = RecallSignals(avg_cosine=0.5, distinct_queries=3, total_hits=10)
    c = score_components(mem, _now(), 90.0, entity_count=1, signals=sig)
    assert c["diversity"] == pytest.approx(0.6)


def test_score_recency_true_halflife() -> None:
    """At age=half_life, recency=0.5 exactly (regression guard)."""
    mem = Memory(text="x", embedding=[0.0], created_at=_aged_iso(90))
    c = score_components(
        mem, _now(), 90.0,
        entity_count=1, signals=RecallSignals(0.0, 0, 0),
    )
    assert c["recency"] == pytest.approx(0.5, abs=1e-3)


def test_score_consolidation_uses_version() -> None:
    """consolidation = (version - 1) / 5, capped at 1.0."""
    mem = Memory(text="x", embedding=[0.0], version=3)
    c = score_components(
        mem, _now(), 90.0,
        entity_count=1, signals=RecallSignals(0.0, 0, 0),
    )
    assert c["consolidation"] == pytest.approx(0.4)


def test_score_frequency_log_scale() -> None:
    """frequency = log1p(rc) / log1p(10), saturates at 10."""
    import math

    mem0 = Memory(text="x", embedding=[0.0], recall_count=0)
    mem5 = Memory(text="x", embedding=[0.0], recall_count=5)
    mem10 = Memory(text="x", embedding=[0.0], recall_count=10)
    mem100 = Memory(text="x", embedding=[0.0], recall_count=100)

    c0 = score_components(mem0, _now(), 90.0, 1, RecallSignals(0.0, 0, 0))
    c5 = score_components(mem5, _now(), 90.0, 1, RecallSignals(0.0, 0, 0))
    c10 = score_components(mem10, _now(), 90.0, 1, RecallSignals(0.0, 0, 0))
    c100 = score_components(mem100, _now(), 90.0, 1, RecallSignals(0.0, 0, 0))

    assert c0["frequency"] == 0.0
    assert c5["frequency"] == pytest.approx(math.log1p(5) / math.log1p(10))
    assert c10["frequency"] == pytest.approx(1.0)
    assert c100["frequency"] == 1.0  # clamped


def test_weighted_score_in_unit_range() -> None:
    """Weighted sum always in [0, 1]."""
    mem = Memory(
        text="x", embedding=[0.0], recall_count=5, version=3,
        created_at=_aged_iso(30),
    )
    sig = RecallSignals(avg_cosine=0.7, distinct_queries=2, total_hits=5)
    s = weighted_score(
        mem, _now(), 90.0, DEFAULT_WEIGHTS,
        entity_count=3, signals=sig,
    )
    assert 0.0 <= s <= 1.0


def test_score_gap_a_regression_250d_single_entity() -> None:
    """The flagship Gap A regression: 250d cold single-entity row scores < 0.10
    at default weights — so default gates will archive it."""
    mem = Memory(text="x", embedding=[0.0], created_at=_aged_iso(250))
    s = weighted_score(
        mem, _now(), 90.0, DEFAULT_WEIGHTS,
        entity_count=1, signals=RecallSignals(0.0, 0, 0),
    )
    assert s < 0.10, (
        f"Gap A regression: expected score < 0.10 for cold single-entity row, got {s}"
    )


def test_default_half_life_is_90_days() -> None:
    """Regression guard — default half-life is 90 days."""
    assert DEFAULT_HALF_LIFE_DAYS == 90.0
