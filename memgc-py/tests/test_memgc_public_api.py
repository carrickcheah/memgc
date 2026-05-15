"""Direct coverage for the 5 public methods on `MemGC`.

The other test modules call `extract()`, `consolidate()`, `dreaming()` at
module level and bypass the `MemGC.*` wrappers. These tests exercise
the wrappers themselves: arg defaulting, storage threading, lazy LLM
property loading, and `Answer` dataclass return shape.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from memgc import Answer, MemGC, Memory
from memgc.schema import EMBEDDING_DIM

from .conftest import MockEmbedder, MockLlm, QueuedMockLlm


def test_open_creates_database(tmp_path: Path) -> None:
    db_path = tmp_path / "open.db"
    mc = MemGC.open(db_path, embedder=MockEmbedder())  # type: ignore[arg-type]
    try:
        assert db_path.exists()
        assert mc.db_path == db_path
    finally:
        mc.close()


def test_context_manager_closes_storage(tmp_path: Path) -> None:
    db_path = tmp_path / "ctx.db"
    with MemGC.open(db_path, embedder=MockEmbedder()) as mc:  # type: ignore[arg-type]
        assert mc.db_path == db_path
    # storage.close() is idempotent; calling close() twice should not error.
    # The context manager guarantees one close on exit.


def test_extract_wrapper_persists_memories(tmp_path: Path) -> None:
    # _parse_facts expects "Speaker: fact" lines, not JSON.
    llm = MockLlm("Jon: Gina runs Marley Studio.")
    mc = MemGC.open(
        tmp_path / "extract.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
        llm=llm,  # type: ignore[arg-type]
    )
    try:
        ids = mc.extract([{"speaker": "Jon", "text": "Gina runs Marley Studio."}])
        assert len(ids) == 1
        rows = mc.storage.list_active()
        assert len(rows) == 1
        assert rows[0].text == "Gina runs Marley Studio."
        assert rows[0].speaker == "Jon"
        assert rows[0].status == "active"
    finally:
        mc.close()


def test_consolidate_wrapper_returns_yaml_string(tmp_path: Path) -> None:
    yaml_response = (
        "identity:\n  - Jon: writer\ngoals:\n  - finish novel\nrecent_events: []\n"
    )
    llm = MockLlm(yaml_response)
    mc = MemGC.open(
        tmp_path / "cons.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
        llm=llm,  # type: ignore[arg-type]
    )
    try:
        out = mc.consolidate([{"speaker": "Jon", "text": "I'm working on my novel."}])
        assert isinstance(out, str)
        assert "identity" in out
        assert "Jon" in out
        # Not persisted: no rows in storage after consolidate.
        assert mc.storage.list_active() == []
    finally:
        mc.close()


def test_consolidate_wrapper_rejects_empty_input(tmp_path: Path) -> None:
    mc = MemGC.open(
        tmp_path / "cons_empty.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
        llm=MockLlm("identity: []\n"),  # type: ignore[arg-type]
    )
    try:
        with pytest.raises(ValueError, match="at least one message"):
            mc.consolidate([])
    finally:
        mc.close()


def test_dreaming_wrapper_returns_dream_dataclass(tmp_path: Path) -> None:
    """mc.dreaming(into=...) returns a Dream with status='completed' and writes output DB."""
    import json
    from datetime import UTC, datetime, timedelta

    from memgc.dream import Dream

    src = tmp_path / "dreaming.db"
    out = tmp_path / "dreaming-out.db"
    # MockLlm returns a fixed JSON that works for both Judge and Insight calls
    mock_response = json.dumps({"decision": "KEEP", "reason": "test", "new_facts": []})
    mc = MemGC.open(src, embedder=MockEmbedder(), llm=MockLlm(mock_response))  # type: ignore[arg-type]
    try:
        # Insert a back-dated memory so it falls in the COLD partition
        old_ts = (datetime.now(UTC) - timedelta(days=365)).isoformat()
        old = Memory(
            id="m-old",
            text="ancient fact",
            speaker="Jon",
            hash="h-old",
            embedding=[0.0] * EMBEDDING_DIM,
            created_at=old_ts,
            last_recalled_at=old_ts,
            recall_count=0,
        )
        mc.storage.insert(old)
        dream = mc.dreaming(into=out)
        assert isinstance(dream, Dream)
        assert dream.status == "completed", f"got {dream.status}: {dream.error}"
        assert dream.output_path == out
        assert out.exists()
        assert dream.stats.scanned >= 1
    finally:
        mc.close()


def test_answer_wrapper_returns_answer_dataclass(tmp_path: Path) -> None:
    # Queue: 1 Analyzer + 6 Selector⇔Adder + 7 Generator + 1 Verifier = 15 calls.
    # All Generators return the same string so self-consistency vote is trivial.
    analyzer_response = '{"sub_questions": [{"text": "What does Jon do?", "speakers": ["Jon"]}]}'
    selector_response = '{"keep": []}'
    adder_response = '{"keep": [], "probe": null}'
    generator_response = "Jon writes novels."
    verifier_response = '{"verdict": "ACCEPT", "feedback": ""}'
    queue = (
        [analyzer_response]
        + [selector_response, adder_response] * 3  # 3 iterations x 2 calls
        + [generator_response] * 7  # N=7 self-consistency
        + [verifier_response]
    )
    llm = QueuedMockLlm(queue)
    mc = MemGC.open(
        tmp_path / "answer.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
        llm=llm,  # type: ignore[arg-type]
    )
    try:
        # No memories in DB — pool will be empty but PRISM still runs.
        result = mc.answer("What does Jon do?", use_reranker=False)
        assert isinstance(result, Answer)
        assert isinstance(result.text, str) and result.text
        assert isinstance(result.memories, list)
        assert isinstance(result.elapsed_s, float) and result.elapsed_s >= 0
        assert "input" in result.tokens and "output" in result.tokens
        # str(answer) returns .text directly (Answer.__str__).
        assert str(result) == result.text
    finally:
        mc.close()
