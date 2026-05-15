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


def test_dreaming_wrapper_archives_below_threshold(tmp_path: Path) -> None:
    mc = MemGC.open(
        tmp_path / "dreaming.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
    )
    try:
        # Insert a memory directly via storage and back-date it so it
        # falls below the decay threshold immediately.
        from datetime import UTC, datetime, timedelta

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
        stats = mc.dreaming(threshold=0.5, half_life_days=30.0)
        assert stats.archived == 1
        assert stats.scanned == 1
        assert stats.kept == 0
        # Confirm wrapper actually defaults: calling with no args also works.
        # Insert another fresh memory and run with defaults — it shouldn't archive.
        fresh = Memory(
            id="m-new",
            text="recent fact",
            speaker="Jon",
            hash="h-new",
            embedding=[0.0] * EMBEDDING_DIM,
            recall_count=10,
        )
        mc.storage.insert(fresh)
        stats = mc.dreaming()
        assert stats.archived == 0
        assert stats.scanned == 1  # only the fresh one survived from prior dreaming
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
