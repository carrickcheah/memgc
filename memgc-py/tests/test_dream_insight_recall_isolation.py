"""Phase 5 insight rows (kind='insight') must NEVER surface in _recall().

They are LLM-synthesized; anti-hallucination policy says they don't bind
to evidence until a future Deep phase promotes them. If they leak into
recall, the Generator sees noise.
"""

from __future__ import annotations

import hashlib
from pathlib import Path

from memgc import MemGC
from memgc.schema import Memory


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


def test_insight_kind_not_in_recall(tmp_path: Path) -> None:
    """A memory with kind='insight' must NOT appear in _recall() results."""
    emb = _Emb()
    with MemGC.open(tmp_path / "i.db", embedder=emb) as mc:
        # Use different texts so hash uniqueness constraint is not triggered
        extracted_text = "Alice prefers afternoon meetings"
        insight_text = "Alice insight: she prefers afternoons in general"
        extracted = Memory(text=extracted_text, embedding=emb.embed_one(extracted_text))
        insight = Memory(
            text=insight_text, embedding=emb.embed_one(insight_text), kind="insight"
        )
        mc.storage.insert(extracted)
        mc.storage.insert(insight)

        results = mc._recall(extracted_text, k=10)
        result_ids = {m.id for m in results}
        assert extracted.id in result_ids, "extracted memory must be recallable"
        assert insight.id not in result_ids, (
            "regression: kind='insight' row leaked into _recall()"
        )


def test_narrative_kind_not_in_recall(tmp_path: Path) -> None:
    """kind='narrative' (diary entries) must also be excluded."""
    emb = _Emb()
    with MemGC.open(tmp_path / "n.db", embedder=emb) as mc:
        text = "Today's dream ran 6 minutes"
        narrative = Memory(text=text, embedding=emb.embed_one(text), kind="narrative")
        mc.storage.insert(narrative)
        results = mc._recall(text, k=10)
        assert narrative.id not in {m.id for m in results}


def test_summary_kind_is_in_recall(tmp_path: Path) -> None:
    """kind='summary' (canonical merged rows) MUST be recallable."""
    emb = _Emb()
    with MemGC.open(tmp_path / "s.db", embedder=emb) as mc:
        text = "Alice likes blue"
        canonical = Memory(text=text, embedding=emb.embed_one(text), kind="summary")
        mc.storage.insert(canonical)
        results = mc._recall(text, k=10)
        assert canonical.id in {m.id for m in results}
