"""v1 schema migration tests — new tables and columns."""

from __future__ import annotations

from pathlib import Path

import numpy as np

from memgc.schema import EMBEDDING_DIM, Memory
from memgc.storage import Storage


def _fake_embedding(seed: int) -> list[float]:
    """Deterministic unit-normalized vector for tests."""
    rng = np.random.default_rng(seed)
    v = rng.standard_normal(EMBEDDING_DIM).astype(np.float32)
    return (v / np.linalg.norm(v)).tolist()


def test_storage_creates_session_tables(tmp_path: Path) -> None:
    """New tables session, session_message, memory_provenance exist after open."""
    storage = Storage(tmp_path / "s.db")
    rows = storage.conn.execute(
        "SELECT name FROM sqlite_master WHERE type='table' AND name IN "
        "('session', 'session_message', 'memory_provenance')"
    ).fetchall()
    names = {r[0] for r in rows}
    assert names == {"session", "session_message", "memory_provenance"}


def test_storage_creates_recall_log_table(tmp_path: Path) -> None:
    """memory_recall_log table exists with the right columns."""
    storage = Storage(tmp_path / "s.db")
    cols = {
        r[1]
        for r in storage.conn.execute("PRAGMA table_info(memory_recall_log)").fetchall()
    }
    assert cols >= {"memory_id", "query_hash", "cosine", "ts"}


def test_storage_creates_dream_audit_tables(tmp_path: Path) -> None:
    """dream_log + dream_decision tables exist."""
    storage = Storage(tmp_path / "s.db")
    rows = storage.conn.execute(
        "SELECT name FROM sqlite_master WHERE type='table' AND name IN "
        "('dream_log', 'dream_decision')"
    ).fetchall()
    names = {r[0] for r in rows}
    assert names == {"dream_log", "dream_decision"}


def test_memory_table_has_new_columns(tmp_path: Path) -> None:
    """memory table gets kind, promoted_at, importance columns."""
    storage = Storage(tmp_path / "s.db")
    cols = {
        r[1] for r in storage.conn.execute("PRAGMA table_info(memory)").fetchall()
    }
    assert "kind" in cols
    assert "promoted_at" in cols
    assert "importance" in cols


def test_memory_kind_promoted_importance_roundtrip(tmp_path: Path) -> None:
    """kind / promoted_at / importance must round-trip through insert + get_by_id.

    Regression guard: before this commit, insert() didn't write these fields
    and _row_to_memory() didn't read them, so they silently reverted to the
    dataclass defaults on every read.
    """
    storage = Storage(tmp_path / "s.db")
    m = Memory(
        text="user prefers concise summaries",
        speaker="alice",
        date="2026-01-01",
        embedding=_fake_embedding(seed=42),
        kind="insight",
        importance=0.7,
        promoted_at="2026-01-01T00:00:00+00:00",
    )
    storage.insert(m)

    got = storage.get_by_id(m.id)
    assert got is not None
    assert got.kind == "insight"
    assert got.importance == 0.7
    assert got.promoted_at == "2026-01-01T00:00:00+00:00"
    storage.close()
