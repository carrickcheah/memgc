"""Tests for sweep() — decay-based archival."""

from __future__ import annotations

from datetime import UTC, datetime, timedelta

from memgc import MemGC
from memgc.schema import Memory
from memgc.sweep import _score, sweep


def _aged_iso(days_ago: float) -> str:
    return (datetime.now(UTC) - timedelta(days=days_ago)).isoformat()


def test_score_fresh_memory_is_one() -> None:
    mem = Memory(text="fresh", embedding=[0.0])
    score = _score(mem, datetime.fromisoformat(mem.created_at), half_life_days=90.0)
    assert score == 1.0  # age=0, recall=0 → (0+1)*exp(0)


def test_sweep_archives_old_low_recall(mc: MemGC) -> None:
    mem = Memory(
        text="ancient untouched fact",
        embedding=mc.embedder.embed_one("ancient untouched fact"),
        created_at=_aged_iso(days_ago=300),
    )
    mc.storage.insert(mem)

    archived = sweep(mc.storage, threshold=0.1, half_life_days=90.0)
    assert archived == 1
    assert len(mc.storage.list_active()) == 0


def test_sweep_keeps_fresh_memory(mc: MemGC) -> None:
    mem = Memory(text="fresh fact", embedding=mc.embedder.embed_one("fresh fact"))
    mc.storage.insert(mem)

    assert sweep(mc.storage, threshold=0.1) == 0
    assert len(mc.storage.list_active()) == 1


def test_sweep_high_recall_count_protects_old(mc: MemGC) -> None:
    mem = Memory(
        text="popular old fact",
        embedding=mc.embedder.embed_one("popular old fact"),
        created_at=_aged_iso(days_ago=200),
        recall_count=100,
    )
    mc.storage.insert(mem)

    # score = 101 * exp(-200/90) ≈ 10.95, well above threshold
    assert sweep(mc.storage, threshold=0.1, half_life_days=90.0) == 0
    assert len(mc.storage.list_active()) == 1


def test_sweep_uses_last_recalled_at_when_set(mc: MemGC) -> None:
    # Created long ago but recently recalled → should NOT be archived.
    mem = Memory(
        text="recalled recently",
        embedding=mc.embedder.embed_one("recalled recently"),
        created_at=_aged_iso(days_ago=300),
        last_recalled_at=_aged_iso(days_ago=1),
    )
    mc.storage.insert(mem)

    archived = sweep(mc.storage, threshold=0.1, half_life_days=90.0)
    assert archived == 0
