"""mc.explain(selector) tests — match by id / substring / entity."""

from __future__ import annotations

from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest

from memgc import MemGC
from memgc.schema import Memory, MemoryExplanation


@pytest.fixture
def mc(tmp_path: Path):
    """Open MemGC with a deterministic echo embedder (no network)."""
    import hashlib

    class _Emb:
        def embed_one(self, text: str) -> list[float]:
            h = hashlib.sha1(text.encode("utf-8")).digest()
            out: list[float] = []
            while len(out) < 1024:
                for b in h:
                    out.append(b / 255.0)
                    if len(out) >= 1024:
                        break
            return out[:1024]
        def embed(self, texts):
            return [self.embed_one(t) for t in texts]

    with MemGC.open(tmp_path / "e.db", embedder=_Emb()) as m:
        yield m


def test_explain_by_memory_id_returns_score_breakdown(mc) -> None:
    m = Memory(text="hello world", embedding=mc.embedder.embed_one("hello world"))
    mc.storage.insert(m)
    exp = mc.explain(m.id)
    assert isinstance(exp, MemoryExplanation)
    assert exp.memory.id == m.id
    assert set(exp.score_components.keys()) == {
        "frequency", "relevance", "recency", "diversity", "consolidation", "conceptual",
    }
    assert 0.0 <= exp.weighted_score <= 1.0


def test_explain_by_text_substring(mc) -> None:
    txt = "the cat sat on the mat"
    m = Memory(text=txt, embedding=mc.embedder.embed_one(txt))
    mc.storage.insert(m)
    exp = mc.explain("cat sat")
    assert exp.memory.id == m.id


def test_explain_ambiguous_substring_sets_flag(mc) -> None:
    a = Memory(text="apple pie", embedding=mc.embedder.embed_one("apple pie"))
    b = Memory(text="apple sauce", embedding=mc.embedder.embed_one("apple sauce"))
    mc.storage.insert(a)
    mc.storage.insert(b)
    exp = mc.explain("apple")
    assert exp.ambiguous is True
    # First match returned; the other in .related
    assert len(exp.related) == 1


def test_explain_gates_indicate_would_archive_for_cold_row(mc) -> None:
    """Gate results: 300d cold no-recall single-entity row would archive."""
    old_iso = (datetime.now(UTC) - timedelta(days=300)).isoformat()
    m = Memory(
        text="ancient cold fact",
        embedding=mc.embedder.embed_one("ancient cold fact"),
        created_at=old_iso,
    )
    mc.storage.insert(m)
    exp = mc.explain(m.id)
    assert exp.would_archive is True
    # All three gates should fail
    assert exp.gates["min_score"].passes is False
    assert exp.gates["min_recall_count"].passes is False
    assert exp.gates["min_unique_queries"].passes is False


def test_explain_recall_gate_uses_log_hits_not_column(mc) -> None:
    """I2: the min_recall_count gate must read RecallSignals.total_hits (the
    recall-log COUNT the orchestrator uses), not the denormalized
    Memory.recall_count column. A cold row with an inflated column but zero
    logged recalls still archives, matching what dreaming() would do."""
    old_iso = (datetime.now(UTC) - timedelta(days=300)).isoformat()
    m = Memory(
        text="stale fact with a stale counter",
        embedding=mc.embedder.embed_one("stale fact with a stale counter"),
        created_at=old_iso,
        recall_count=1,  # column ≥ threshold, but no memory_recall_log rows
    )
    mc.storage.insert(m)
    exp = mc.explain(m.id)
    # Gate reports the log-hit count (0), not the column (1), so the gate fails —
    # matching the value the orchestrator feeds PromotionGates.archives().
    assert exp.gates["min_recall_count"].actual == 0
    assert exp.gates["min_recall_count"].passes is False
    # A column of 1 only lifts frequency to ~0.07, so the score gate also fails;
    # before the I2 fix the column made the recall gate pass and would_archive
    # was wrongly False, disagreeing with what dreaming() would do.
    assert exp.gates["min_score"].passes is False
    assert exp.would_archive is True


def test_explain_unknown_id_returns_empty_explanation(mc) -> None:
    """Selector with no match returns a placeholder explanation."""
    exp = mc.explain("00000000-0000-0000-0000-000000000000")
    assert (
        "no match" in exp.memory.text.lower()
        or exp.memory.id == "00000000-0000-0000-0000-000000000000"
        or exp.weighted_score == 0.0
    )
