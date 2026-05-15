"""mc.health(deep, fix) tests."""

from __future__ import annotations

import hashlib
from pathlib import Path

from memgc import MemGC
from memgc.schema import HealthReport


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


def test_health_default_returns_basic_counts(tmp_path: Path) -> None:
    with MemGC.open(tmp_path / "h.db", embedder=_Emb()) as mc:
        report = mc.health()
    assert isinstance(report, HealthReport)
    assert report.active_count == 0
    assert report.archived_count == 0
    assert report.embedding_roundtrip_ms is None  # deep=False
    assert report.fixed == []


def test_health_deep_populates_roundtrip(tmp_path: Path) -> None:
    with MemGC.open(tmp_path / "h.db", embedder=_Emb()) as mc:
        report = mc.health(deep=True)
    assert report.embedding_roundtrip_ms is not None
    assert report.embedding_roundtrip_ms >= 0.0
    assert report.vec_index_healthy is not None
    assert report.fts_index_healthy is not None


def test_health_fix_on_clean_db_is_idempotent(tmp_path: Path) -> None:
    with MemGC.open(tmp_path / "h.db", embedder=_Emb()) as mc:
        report = mc.health(fix=True)
    assert report.fixed == []  # nothing to fix on clean DB


def test_health_counts_active_and_archived(tmp_path: Path) -> None:
    from memgc.schema import Memory

    with MemGC.open(tmp_path / "h.db", embedder=_Emb()) as mc:
        m1 = Memory(text="active", embedding=_Emb().embed_one("active"))
        m2 = Memory(text="will archive", embedding=_Emb().embed_one("will archive"))
        mc.storage.insert(m1)
        mc.storage.insert(m2)
        mc.storage.archive_many([m2.id])
        report = mc.health()
    assert report.active_count == 1
    assert report.archived_count == 1


def test_health_counts_pending_insights(tmp_path: Path) -> None:
    from memgc.schema import Memory

    with MemGC.open(tmp_path / "h.db", embedder=_Emb()) as mc:
        emb = _Emb().embed_one("LLM said x")
        insight = Memory(text="LLM said x", embedding=emb, kind="insight")
        mc.storage.insert(insight)
        report = mc.health()
    assert report.pending_insight_count == 1


def test_health_counts_promoted(tmp_path: Path) -> None:
    from memgc.schema import Memory

    with MemGC.open(tmp_path / "h.db", embedder=_Emb()) as mc:
        m = Memory(text="m", embedding=_Emb().embed_one("m"))
        mc.storage.insert(m)
        mc.storage.promote_many([m.id])
        report = mc.health()
    assert report.promoted_count == 1
