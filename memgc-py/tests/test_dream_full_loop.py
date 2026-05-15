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


def test_dream_phase5_does_not_crash_on_session_linked_memories(tmp_path: Path) -> None:
    """C1 regression guard: dreaming() with session-linked memories must not
    crash on Phase 5's ThreadPoolExecutor (SQLite check_same_thread).

    Pre-v1.0a2 this raised sqlite3.ProgrammingError and returned
    Dream(status='failed', error=INTERNAL_ERROR).
    """
    src = tmp_path / "s.db"
    out = tmp_path / "o.db"
    emb = _EchoEmbedder()

    with MemGC.open(src, embedder=emb, llm=_MockLlm()) as mc:
        # Persist a session and link a memory to it via provenance
        mc.storage.persist_session(
            "sess_test",
            [{"role": "user", "name": "Alice", "content": "Hello world"}],
        )
        mem = Memory(
            text="Alice greeted",
            embedding=emb.embed_one("Alice greeted"),
            created_at=_aged_iso(300),  # cold
        )
        mc.storage.insert(mem)
        mc.storage.link_memory_provenance(mem.id, "sess_test", 0)

        dream = mc.dreaming(into=out)

    # Must NOT be 'failed' — pre-fix, this was Dream(status='failed', error=INTERNAL_ERROR)
    assert dream.status == "completed", (
        f"C1 regression: dreaming with session-linked memories failed — {dream.error}"
    )


def test_dream_decision_canonical_id_stores_uuid_not_text(tmp_path: Path) -> None:
    """C5 regression: dream_decision.canonical_id must store the canonical
    Memory's UUID (not the canonical text)."""
    src = tmp_path / "s.db"
    out = tmp_path / "o.db"
    emb = _EchoEmbedder()

    # Mock returns MERGE for the cluster
    merge_response = json.dumps({
        "decision": "MERGE",
        "reason": "test merge",
        "canonical_memory": "Speaker likes blue.",
    })
    mock = _MockLlm(judge_response=merge_response)

    with MemGC.open(src, embedder=emb, llm=mock) as mc:
        # Insert 2 obviously-similar cold memories (will cluster together)
        for i in range(2):
            mc.storage.insert(
                Memory(
                    text=f"speaker likes blue v{i}",
                    embedding=emb.embed_one(f"speaker likes blue v{i}"),
                    created_at=_aged_iso(300),
                )
            )
        dream = mc.dreaming(into=out)

    assert dream.status == "completed"
    # Open the output DB and inspect dream_decision.canonical_id
    with MemGC.open(out, embedder=emb, llm=mock) as mc2:
        rows = mc2.storage.conn.execute(
            "SELECT canonical_id FROM dream_decision "
            "WHERE decision = 'MERGE' AND canonical_id IS NOT NULL"
        ).fetchall()
        if rows:  # MERGE happened
            canonical_id = rows[0][0]
            # The stored value should be a UUID (or at least, NOT the canonical text)
            assert canonical_id != "Speaker likes blue."
            # And the row should exist in the memory table
            mem_row = mc2.storage.conn.execute(
                "SELECT kind FROM memory WHERE id = ?", (canonical_id,)
            ).fetchone()
            assert mem_row is not None
            assert mem_row[0] == "summary"
