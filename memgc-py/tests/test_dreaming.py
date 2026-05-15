"""Tests for dreaming() — decay-based archival.

v0.4.0 (commit 2 of dreaming-full rollout): dreaming() returns DreamStats instead
of bare int. Tests carried over from v0.3.x switch to `.archived` access.
"""

from __future__ import annotations

from datetime import UTC, datetime, timedelta

import pytest

from memgc import MemGC
from memgc.dreaming import (
    DEFAULT_HALF_LIFE_DAYS,
    DEFAULT_THRESHOLD,
    DEFAULT_WEIGHTS,
    ScoreWeights,
    _score,
    _score_components,
    dreaming,
)
from memgc.schema import DreamStats, Memory


def _aged_iso(days_ago: float) -> str:
    return (datetime.now(UTC) - timedelta(days=days_ago)).isoformat()


def test_score_fresh_memory_components() -> None:
    """Fresh memory: only the recency component fires (age=0 → 1.0)."""
    mem = Memory(text="fresh", embedding=[0.0])
    now = datetime.fromisoformat(mem.created_at)
    c = _score_components(mem, now, half_life_days=90.0, entity_count=0)
    assert c["frequency"] == 0.0          # recall_count=0
    assert c["recency"] == pytest.approx(1.0)  # age=0
    assert c["consolidation"] == 0.0      # version=1
    assert c["conceptual"] == 0.0         # entity_count=0
    # Weighted total = 0.30 · 1.0 = 0.30 (recency weight only)
    score = _score(mem, now, 90.0, DEFAULT_WEIGHTS, 0)
    assert score == pytest.approx(0.30)


def test_dreaming_archives_old_low_recall(mc: MemGC) -> None:
    mem = Memory(
        text="ancient untouched fact",
        embedding=mc.embedder.embed_one("ancient untouched fact"),
        created_at=_aged_iso(days_ago=300),
    )
    mc.storage.insert(mem)

    stats = dreaming(mc.storage, threshold=0.1, half_life_days=90.0)
    assert stats.archived == 1
    assert stats.scanned == 1
    assert stats.kept == 0
    assert stats.archived_ids == [mem.id]
    assert len(mc.storage.list_active()) == 0


def test_dreaming_keeps_fresh_memory(mc: MemGC) -> None:
    mem = Memory(text="fresh fact", embedding=mc.embedder.embed_one("fresh fact"))
    mc.storage.insert(mem)

    stats = dreaming(mc.storage, threshold=0.1)
    assert stats.archived == 0
    assert stats.kept == 1
    assert stats.archived_ids == []
    assert len(mc.storage.list_active()) == 1


def test_dreaming_high_recall_count_protects_old(mc: MemGC) -> None:
    mem = Memory(
        text="popular old fact",
        embedding=mc.embedder.embed_one("popular old fact"),
        created_at=_aged_iso(days_ago=200),
        recall_count=100,
    )
    mc.storage.insert(mem)

    # v0.4.0 4-component: freq=log1p(100)/log1p(10)=1.0 (saturated),
    # recency=exp(-ln(2)*200/90)~=0.214 -> score = 0.40*1.0 + 0.30*0.214 = 0.464
    # -> well above threshold 0.1, kept.
    stats = dreaming(mc.storage, threshold=0.1, half_life_days=90.0)
    assert stats.archived == 0
    assert len(mc.storage.list_active()) == 1


def test_dreaming_uses_last_recalled_at_when_set(mc: MemGC) -> None:
    # Created long ago but recently recalled → should NOT be archived.
    mem = Memory(
        text="recalled recently",
        embedding=mc.embedder.embed_one("recalled recently"),
        created_at=_aged_iso(days_ago=300),
        last_recalled_at=_aged_iso(days_ago=1),
    )
    mc.storage.insert(mem)

    stats = dreaming(mc.storage, threshold=0.1, half_life_days=90.0)
    assert stats.archived == 0


# ---- v0.4.0 commit 2 additions ----


def test_dreaming_returns_dreamstats(mc: MemGC) -> None:
    """The return shape itself is a DreamStats — not an int, not a tuple."""
    mem = Memory(text="any fact", embedding=mc.embedder.embed_one("any fact"))
    mc.storage.insert(mem)

    stats = dreaming(mc.storage)
    assert isinstance(stats, DreamStats)
    # All fields populated and self-consistent.
    assert stats.scanned == 1
    assert stats.archived + stats.kept == stats.scanned
    assert stats.elapsed_s >= 0.0
    assert stats.threshold == DEFAULT_THRESHOLD
    assert stats.half_life_days == DEFAULT_HALF_LIFE_DAYS
    assert stats.dry_run is False  # commit 3 will add the dry_run param


def test_dreaming_stats_str_includes_key_fields() -> None:
    """`str(stats)` is operator-friendly — one line, all key numbers."""
    stats = DreamStats(
        scanned=100,
        archived=23,
        kept=77,
        elapsed_s=0.042,
        threshold=0.1,
        half_life_days=90.0,
        archived_ids=["a", "b"],
    )
    s = str(stats)
    assert "scanned=100" in s
    assert "archived=23" in s
    assert "kept=77" in s
    assert "0.042" in s
    assert "0.1" in s
    assert "90.0" in s


def test_dreaming_stats_dry_run_flag_appears_in_str() -> None:
    """The dry-run mode (commit 3) marks itself in the summary line."""
    dry = DreamStats(
        scanned=10, archived=3, kept=7,
        elapsed_s=0.001, threshold=0.1, half_life_days=90.0,
        dry_run=True,
    )
    assert "(dry-run)" in str(dry)
    wet = DreamStats(
        scanned=10, archived=3, kept=7,
        elapsed_s=0.001, threshold=0.1, half_life_days=90.0,
        dry_run=False,
    )
    assert "(dry-run)" not in str(wet)


def test_score_weights_default_sums_to_one() -> None:
    """Defaults add up — gate against silent rebalancing."""
    w = ScoreWeights()
    assert w.frequency + w.recency + w.consolidation + w.conceptual == pytest.approx(1.0)


def test_score_weights_reject_non_unit_sum() -> None:
    """Custom weights must still sum to 1.0; otherwise the score isn't in [0,1]."""
    with pytest.raises(ValueError, match=r"must sum to 1\.0"):
        ScoreWeights(frequency=0.5, recency=0.3, consolidation=0.2, conceptual=0.1)  # 1.1
    with pytest.raises(ValueError, match=r"must sum to 1\.0"):
        ScoreWeights(frequency=0.5, recency=0.3, consolidation=0.1, conceptual=0.05)  # 0.95


def test_score_weights_custom_unit_sum_ok() -> None:
    """A custom unit-sum override is allowed (e.g., heavier recency)."""
    w = ScoreWeights(frequency=0.30, recency=0.40, consolidation=0.20, conceptual=0.10)
    assert w.recency == 0.40


def test_dreaming_dry_run_makes_no_db_writes(mc: MemGC) -> None:
    """dry_run=True computes the archived set but mutates nothing."""
    mem = Memory(
        text="ancient untouched fact",
        embedding=mc.embedder.embed_one("ancient untouched fact"),
        created_at=_aged_iso(days_ago=300),
    )
    mc.storage.insert(mem)

    preview = dreaming(mc.storage, threshold=0.1, half_life_days=90.0, dry_run=True)
    assert preview.dry_run is True
    assert preview.archived == 1
    assert preview.archived_ids == [mem.id]
    # No DB mutation — the memory is still active.
    assert len(mc.storage.list_active()) == 1
    fetched = mc.storage.get_by_id(mem.id)
    assert fetched is not None
    assert fetched.status == "active"

    # Now actually run it. Same target should die.
    real = dreaming(mc.storage, threshold=0.1, half_life_days=90.0, dry_run=False)
    assert real.dry_run is False
    assert real.archived_ids == preview.archived_ids
    assert len(mc.storage.list_active()) == 0


def test_dreaming_dry_run_archived_ids_match_real_run(mc: MemGC) -> None:
    """Operator promise: preview tells you EXACTLY who will die, not roughly."""
    # 3 cold-old memories + 1 popular-old memory; preview should flag the 3.
    cold_ids: list[str] = []
    for i in range(3):
        m = Memory(
            text=f"cold fact {i}",
            embedding=mc.embedder.embed_one(f"cold fact {i}"),
            created_at=_aged_iso(days_ago=300),
        )
        mc.storage.insert(m)
        cold_ids.append(m.id)
    hot = Memory(
        text="popular old fact",
        embedding=mc.embedder.embed_one("popular old fact"),
        created_at=_aged_iso(days_ago=300),
        recall_count=100,
    )
    mc.storage.insert(hot)

    preview = dreaming(mc.storage, threshold=0.1, half_life_days=90.0, dry_run=True)
    assert preview.archived == 3
    assert sorted(preview.archived_ids) == sorted(cold_ids)
    assert hot.id not in preview.archived_ids
    # Sanity: real run matches preview exactly.
    real = dreaming(mc.storage, threshold=0.1, half_life_days=90.0)
    assert sorted(real.archived_ids) == sorted(preview.archived_ids)


def test_mc_dreaming_wrapper_threads_dry_run(mc: MemGC) -> None:
    """The MemGC.dreaming() public wrapper forwards dry_run correctly."""
    m = Memory(
        text="will-survive-dry-run",
        embedding=mc.embedder.embed_one("will-survive-dry-run"),
        created_at=_aged_iso(days_ago=300),
    )
    mc.storage.insert(m)
    preview = mc.dreaming(dry_run=True)
    assert preview.dry_run is True
    assert preview.archived == 1
    assert len(mc.storage.list_active()) == 1  # unchanged


# ---- v0.4.0 commit 4: 4-component score tests ----


def test_score_components_frequency_is_log_scale() -> None:
    """Frequency: log1p(recall_count) / log1p(10). Saturates at 10 recalls."""
    now = datetime.now(UTC)
    mem0 = Memory(text="never recalled", embedding=[0.0])
    mem1 = Memory(text="one recall", embedding=[0.0], recall_count=1)
    mem10 = Memory(text="ten recalls", embedding=[0.0], recall_count=10)
    mem100 = Memory(text="hundred recalls", embedding=[0.0], recall_count=100)

    assert _score_components(mem0, now, 90.0, 0)["frequency"] == 0.0
    # log1p(1) / log1p(10) = ln(2) / ln(11) = 0.693 / 2.398 ~= 0.289
    assert _score_components(mem1, now, 90.0, 0)["frequency"] == pytest.approx(
        0.289, abs=0.001
    )
    assert _score_components(mem10, now, 90.0, 0)["frequency"] == pytest.approx(1.0)
    # 100 recalls saturates at 1.0 (log scale's bounded ceiling).
    assert _score_components(mem100, now, 90.0, 0)["frequency"] == 1.0


def test_score_components_recency_is_true_half_life() -> None:
    """Regression guard for the v0.3.x -> v0.4.0 math fix.

    Under v0.3.x's exp(-age/h), recency at age=half_life returned 0.368 (1/e),
    despite the parameter being named 'half_life'. v0.4.0 uses
    exp(-ln(2)*age/h) so age=half_life returns exactly 0.5.
    """
    half_life = 90.0
    one_half_life_ago = (datetime.now(UTC) - timedelta(days=half_life)).isoformat()
    mem = Memory(text="half-life old", embedding=[0.0], created_at=one_half_life_ago)
    c = _score_components(mem, datetime.now(UTC), half_life, 0)
    assert c["recency"] == pytest.approx(0.5, abs=1e-6)
    # Two half-lives gives 0.25.
    two_half_lives_ago = (datetime.now(UTC) - timedelta(days=2 * half_life)).isoformat()
    mem2 = Memory(text="2 half-lives", embedding=[0.0], created_at=two_half_lives_ago)
    c2 = _score_components(mem2, datetime.now(UTC), half_life, 0)
    assert c2["recency"] == pytest.approx(0.25, abs=1e-6)


def test_score_components_consolidation_uses_version() -> None:
    """Consolidation: (version - 1) / 5, capped at 1.0."""
    now = datetime.now(UTC)
    base = {"text": "x", "embedding": [0.0]}
    assert _score_components(Memory(**base, version=1), now, 90.0, 0)[
        "consolidation"
    ] == 0.0
    assert _score_components(Memory(**base, version=2), now, 90.0, 0)[
        "consolidation"
    ] == pytest.approx(0.2)
    assert _score_components(Memory(**base, version=6), now, 90.0, 0)[
        "consolidation"
    ] == pytest.approx(1.0)
    # Cap at 1.0 even for runaway versions.
    assert _score_components(Memory(**base, version=20), now, 90.0, 0)[
        "consolidation"
    ] == 1.0


def test_score_components_conceptual_uses_entity_count() -> None:
    """Conceptual: entity_count / 6, capped at 1.0."""
    now = datetime.now(UTC)
    mem = Memory(text="x", embedding=[0.0])
    assert _score_components(mem, now, 90.0, entity_count=0)["conceptual"] == 0.0
    assert _score_components(mem, now, 90.0, entity_count=3)[
        "conceptual"
    ] == pytest.approx(0.5)
    assert _score_components(mem, now, 90.0, entity_count=6)["conceptual"] == 1.0
    # 10 entities still 1.0 (saturated).
    assert _score_components(mem, now, 90.0, entity_count=10)["conceptual"] == 1.0


def test_dreaming_entity_rich_memory_survives_aging(mc: MemGC) -> None:
    """The conceptual component does real work: an old + cold but
    entity-rich memory should survive a dreaming that kills a plain old-cold."""
    # Plain cold-old (300d, rc=0, no entities): score = 0.30 * 0.099 = 0.0297
    plain = Memory(
        text="cold lonely fact",
        embedding=mc.embedder.embed_one("cold lonely fact"),
        created_at=_aged_iso(days_ago=300),
    )
    mc.storage.insert(plain)
    # Entity-rich cold-old: 6 entities -> conceptual=1.0
    # score = 0.30 * 0.099 + 0.10 * 1.0 = 0.130
    rich = Memory(
        text="cold but connected fact",
        embedding=mc.embedder.embed_one("cold but connected fact"),
        created_at=_aged_iso(days_ago=300),
    )
    mc.storage.insert(
        rich,
        entities=[
            ("Alice", "person"),
            ("Bob", "person"),
            ("Charlie", "person"),
            ("Diana", "person"),
            ("Eve", "person"),
            ("Frank", "person"),
        ],
    )

    # Threshold 0.05 (the new default): kills plain (0.0297), keeps rich (0.130).
    stats = dreaming(mc.storage, threshold=0.05, half_life_days=90.0)
    assert stats.archived == 1
    assert stats.archived_ids == [plain.id]
    survivors = {m.id for m in mc.storage.list_active()}
    assert rich.id in survivors
    assert plain.id not in survivors


def test_dreaming_uses_default_threshold_below_old_threshold() -> None:
    """v0.4.0 default threshold is 0.05 (down from 0.10).

    Regression guard so a refactor doesn't silently restore the old default
    against the new score scale.
    """
    assert DEFAULT_THRESHOLD == 0.05
    assert DEFAULT_HALF_LIFE_DAYS == 90.0


def test_dreaming_archives_using_combined_score(mc: MemGC) -> None:
    """Component compensation: each component is below threshold individually,
    but the weighted sum is above and the memory survives."""
    # Memory with mild signals across all four components:
    #   - 60 day age, recency = exp(-ln(2)*60/90) ~= 0.630
    #   - recall_count=3, frequency = log1p(3)/log1p(10) ~= 0.578
    #   - version=3, consolidation = 0.4
    #   - 3 entities, conceptual = 0.5
    # Combined = 0.40*0.578 + 0.30*0.630 + 0.20*0.4 + 0.10*0.5 = 0.550
    # Well above 0.05, so survives.
    mem = Memory(
        text="multi-signal memory",
        embedding=mc.embedder.embed_one("multi-signal memory"),
        created_at=_aged_iso(days_ago=60),
        recall_count=3,
        version=3,
    )
    mc.storage.insert(
        mem,
        entities=[("X", "person"), ("Y", "person"), ("Z", "person")],
    )
    stats = dreaming(mc.storage, threshold=0.05, half_life_days=90.0)
    assert stats.archived == 0
    assert len(mc.storage.list_active()) == 1


def test_dreaming_weights_override_changes_outcome(mc: MemGC) -> None:
    """Custom weights actually change who lives — a high-frequency memory
    with no other signals dies under recency-heavy weights and survives
    under frequency-heavy weights.

    Setup: 300d old (recency ~= 0.099), rc=3 (frequency ~= 0.578), no entities,
    version=1 (consolidation = 0).
    """
    mem = Memory(
        text="popular ancient",
        embedding=mc.embedder.embed_one("popular ancient"),
        created_at=_aged_iso(days_ago=300),
        recall_count=3,
    )
    mc.storage.insert(mem)

    # Recency-heavy: 0.10*freq + 0.80*rec + 0.05*cons + 0.05*conc
    # = 0.10*0.578 + 0.80*0.099 + 0 + 0 = 0.058 + 0.079 = 0.137 - WAIT this is above 0.05
    # Try threshold=0.15 to make it die.
    recency_heavy = ScoreWeights(
        frequency=0.10, recency=0.80, consolidation=0.05, conceptual=0.05
    )
    preview_recency = dreaming(
        mc.storage,
        threshold=0.15,
        half_life_days=90.0,
        weights=recency_heavy,
        dry_run=True,
    )
    # Recency-heavy: 0.10*0.578 + 0.80*0.099 = 0.137 < 0.15 -> dies
    assert preview_recency.archived == 1

    # Frequency-heavy: 0.80*0.578 + 0.10*0.099 + ... = 0.462 + 0.010 = 0.472
    freq_heavy = ScoreWeights(
        frequency=0.80, recency=0.10, consolidation=0.05, conceptual=0.05
    )
    preview_freq = dreaming(
        mc.storage,
        threshold=0.15,
        half_life_days=90.0,
        weights=freq_heavy,
        dry_run=True,
    )
    # Frequency-heavy: 0.80*0.578 + 0.10*0.099 = 0.472 > 0.15 -> kept
    assert preview_freq.archived == 0
