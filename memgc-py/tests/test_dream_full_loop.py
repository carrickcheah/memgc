"""End-to-end dreaming() pipeline test with mock LLM.

Verifies the full Light → REM → Deep pipeline:
- Input DB untouched
- Output DB created at into=
- Dream.status == 'completed'
- Diary file written
- dream_log row present in output DB
"""

from __future__ import annotations

import hashlib
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any

from memgc import MemGC
from memgc.dream import Dream, DreamErrorType
from memgc.llm.base import ChatResponse
from memgc.schema import Memory


@dataclass
class _MockLlm:
    """Returns canned JSON for both Judge and Insight prompts.

    Distinguishes by looking at the user message content:
    - Judge prompt contains 'KEEP | ARCHIVE | MERGE | PRUNE'
    - Insight prompt contains 'new_facts'
    """

    judge_response: str = field(default_factory=lambda: json.dumps(
        {"decision": "ARCHIVE", "reason": "test archive"}
    ))
    insight_response: str = field(default_factory=lambda: json.dumps(
        {"new_facts": []}
    ))
    calls: list[list[Any]] = field(default_factory=list)

    def chat(
        self,
        messages: list[Any],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Any = None,
    ) -> ChatResponse:
        self.calls.append(messages)
        user_content = " ".join(
            getattr(m, "content", "") if hasattr(m, "content")
            else m.get("content", "")
            for m in messages
        )
        text = self.insight_response if "new_facts" in user_content else self.judge_response
        return ChatResponse(
            content=text,
            input_tokens=100,
            output_tokens=30,
        )


class _EchoEmbedder:
    """Deterministic embedder: returns fixed-length vector seeded from text."""

    def embed_one(self, text: str) -> list[float]:
        h = hashlib.sha1(text.encode("utf-8")).digest()
        out: list[float] = []
        while len(out) < 1024:
            for b in h:
                out.append(b / 255.0)
                if len(out) >= 1024:
                    break
        return out[:1024]

    def embed(self, texts: list[str]) -> list[list[float]]:
        return [self.embed_one(t) for t in texts]


def _aged_iso(days_ago: float) -> str:
    return (datetime.now(UTC) - timedelta(days=days_ago)).isoformat()


def test_dream_full_loop_input_db_untouched(tmp_path: Path) -> None:
    src = tmp_path / "src.db"
    out = tmp_path / "out.db"
    diary = tmp_path / "out.diary.md"
    mock = _MockLlm()
    emb = _EchoEmbedder()

    with MemGC.open(src, embedder=emb, llm=mock) as mc:
        for i in range(5):
            mc.storage.insert(
                Memory(
                    text=f"ancient fact {i}",
                    embedding=emb.embed_one(f"ancient fact {i}"),
                    created_at=_aged_iso(300),
                )
            )

        src_hash_pre = hashlib.sha1(src.read_bytes()).hexdigest()
        dream = mc.dreaming(into=out, diary_path=diary)

    assert isinstance(dream, Dream)
    assert dream.status == "completed", f"got {dream.status}: {dream.error}"
    assert dream.output_path == out
    assert dream.diary_path == diary
    assert diary.exists()
    # Source DB must not have been mutated
    assert hashlib.sha1(src.read_bytes()).hexdigest() == src_hash_pre


def test_dream_into_existing_path_returns_failed(tmp_path: Path) -> None:
    src = tmp_path / "s.db"
    out = tmp_path / "o.db"
    out.write_text("existing")
    emb = _EchoEmbedder()
    with MemGC.open(src, embedder=emb, llm=_MockLlm()) as mc:
        dream = mc.dreaming(into=out)
    assert dream.status == "failed"
    assert dream.error is not None
    assert dream.error.type == DreamErrorType.OUTPUT_PATH_BLOCKED


def test_dream_completed_writes_dream_log_row(tmp_path: Path) -> None:
    """After dreaming(), the output DB has a dream_log row with status='completed'."""
    src = tmp_path / "s.db"
    out = tmp_path / "o.db"
    emb = _EchoEmbedder()

    with MemGC.open(src, embedder=emb, llm=_MockLlm()) as mc:
        mc.storage.insert(
            Memory(
                text="x",
                embedding=emb.embed_one("x"),
                created_at=_aged_iso(300),
            )
        )
        dream = mc.dreaming(into=out)

    assert dream.status == "completed"

    with MemGC.open(out, embedder=emb, llm=_MockLlm()) as mc2:
        rows = mc2.storage.conn.execute(
            "SELECT status, scanned FROM dream_log"
        ).fetchall()
        assert len(rows) == 1
        assert rows[0][0] == "completed"
        assert rows[0][1] >= 1
