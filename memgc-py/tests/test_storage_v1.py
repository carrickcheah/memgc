"""v1 schema migration tests — new tables and columns."""

from __future__ import annotations

import hashlib
from pathlib import Path

import numpy as np
import pytest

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


def test_storage_clone_to_path_copies_db_byte_for_byte(tmp_path: Path) -> None:
    """clone_to_path produces a new DB with the same content."""
    src_path = tmp_path / "src.db"
    storage = Storage(src_path)
    mem = Memory(text="hello", embedding=[0.0] * 1024)
    storage.insert(mem)
    storage.close()

    # Source hash before clone
    src_hash_before = hashlib.sha1(src_path.read_bytes()).hexdigest()

    # Reopen and clone
    storage = Storage(src_path)
    dst_path = tmp_path / "dst.db"
    storage.clone_to_path(dst_path)
    storage.close()

    # Source untouched
    assert hashlib.sha1(src_path.read_bytes()).hexdigest() == src_hash_before
    # Destination exists
    assert dst_path.exists()
    # Destination is openable and contains the same row
    dst_storage = Storage(dst_path)
    rows = dst_storage.conn.execute("SELECT id, text FROM memory").fetchall()
    assert len(rows) == 1
    assert rows[0][1] == "hello"
    dst_storage.close()


def test_storage_clone_to_path_refuses_existing_destination(tmp_path: Path) -> None:
    """clone_to_path raises FileExistsError when destination exists."""
    storage = Storage(tmp_path / "src.db")
    dst = tmp_path / "dst.db"
    dst.write_text("existing")
    with pytest.raises(FileExistsError):
        storage.clone_to_path(dst)


def test_storage_persist_session_writes_session_and_messages(tmp_path: Path) -> None:
    """persist_session writes a session row + N session_message rows."""
    storage = Storage(tmp_path / "p.db")
    session_id = "sess_test_001"
    messages = [
        {"role": "user", "name": "Alice", "content": "Hi Bob, how was Paris?"},
        {"role": "user", "name": "Bob", "content": "Paris was great. Saw the Louvre."},
    ]
    storage.persist_session(session_id, messages, session_date="2026-01-15")
    rows = storage.conn.execute(
        "SELECT id, speaker_a, speaker_b FROM session WHERE id = ?", (session_id,)
    ).fetchall()
    assert len(rows) == 1
    assert {rows[0][1], rows[0][2]} == {"Alice", "Bob"}
    msg_rows = storage.conn.execute(
        "SELECT idx, speaker, text FROM session_message WHERE session_id = ? ORDER BY idx",
        (session_id,),
    ).fetchall()
    assert len(msg_rows) == 2
    assert msg_rows[0][1] == "Alice"
    assert "Paris" in msg_rows[0][2]


def test_storage_persist_session_idempotent(tmp_path: Path) -> None:
    """Persisting the same session_id twice does not duplicate messages."""
    storage = Storage(tmp_path / "p.db")
    session_id = "sess_idemp"
    messages = [{"role": "user", "name": "Alice", "content": "Hi"}]
    storage.persist_session(session_id, messages)
    storage.persist_session(session_id, messages)
    count = storage.conn.execute(
        "SELECT COUNT(*) FROM session_message WHERE session_id = ?", (session_id,)
    ).fetchone()[0]
    assert count == 1


def test_extract_links_memory_provenance_to_session(tmp_path: Path) -> None:
    """After mc.extract(), each new memory has a memory_provenance row pointing
    to the session that produced it."""
    from memgc import MemGC

    from .conftest import MockEmbedder, MockLlm

    llm = MockLlm("Alice: loves hiking on weekends")
    with MemGC.open(tmp_path / "prov.db", embedder=MockEmbedder(), llm=llm) as mc:  # type: ignore[arg-type]
        ids = mc.extract(
            [{"role": "user", "name": "Alice", "content": "I love hiking."}],
            session_date="2026-01-15",
        )
        # At least one memory created
        assert len(ids) >= 1
        # Each memory has a provenance row
        for mid in ids:
            rows = mc.storage.conn.execute(
                "SELECT session_id FROM memory_provenance WHERE memory_id = ?", (mid,)
            ).fetchall()
            assert len(rows) >= 1
            session_id = rows[0][0]
            # And the session itself exists
            sess = mc.storage.conn.execute(
                "SELECT speaker_a FROM session WHERE id = ?", (session_id,)
            ).fetchone()
            assert sess is not None
            assert sess[0] == "Alice"


def test_mc_extract_accepts_session_id_arg(tmp_path: Path) -> None:
    """MemGC.extract() optionally accepts session_id; if given, provenance uses it."""
    from memgc import MemGC

    from .conftest import MockEmbedder, MockLlm

    llm = MockLlm("Alice: loves hiking on weekends")
    with MemGC.open(tmp_path / "sid.db", embedder=MockEmbedder(), llm=llm) as mc:  # type: ignore[arg-type]
        ids = mc.extract(
            [{"role": "user", "name": "Alice", "content": "I love hiking."}],
            session_date="2026-01-15",
            session_id="sess_explicit_123",
        )
        for mid in ids:
            rows = mc.storage.conn.execute(
                "SELECT session_id FROM memory_provenance WHERE memory_id = ?", (mid,)
            ).fetchall()
            assert any(r[0] == "sess_explicit_123" for r in rows)


def test_storage_log_recall_batch_writes_rows(tmp_path: Path) -> None:
    """log_recall_batch persists per-recall (memory_id, query_hash, cosine, ts) tuples."""
    from memgc.schema import Memory

    storage = Storage(tmp_path / "r.db")
    mem = Memory(text="x", embedding=[0.0] * 1024)
    storage.insert(mem)

    hits = [(mem.id, 0.83), (mem.id, 0.91)]
    storage.log_recall_batch(query="what is x?", hits=hits)
    rows = storage.conn.execute(
        "SELECT cosine FROM memory_recall_log WHERE memory_id = ?",
        (mem.id,),
    ).fetchall()
    assert sorted([float(r[0]) for r in rows]) == [0.83, 0.91]


def test_storage_recall_signals_for_returns_avg_and_distinct(tmp_path: Path) -> None:
    """recall_signals_for returns avg cosine + distinct query_hash count + total."""
    from memgc.schema import Memory, RecallSignals

    storage = Storage(tmp_path / "rs.db")
    mem = Memory(text="x", embedding=[0.0] * 1024)
    storage.insert(mem)
    storage.log_recall_batch(query="alpha?", hits=[(mem.id, 0.8)])
    storage.log_recall_batch(query="beta?", hits=[(mem.id, 0.9)])
    storage.log_recall_batch(query="alpha?", hits=[(mem.id, 0.7)])  # dup query

    sigs = storage.recall_signals_for([mem.id])
    sig = sigs[mem.id]
    assert isinstance(sig, RecallSignals)
    assert sig.avg_cosine == pytest.approx((0.8 + 0.9 + 0.7) / 3, abs=1e-6)
    assert sig.distinct_queries == 2  # alpha + beta
    assert sig.total_hits == 3


def test_storage_recall_signals_for_missing_memory_returns_zeros(tmp_path: Path) -> None:
    """recall_signals_for returns RecallSignals(0, 0, 0) for memories with no log rows."""
    from memgc.schema import RecallSignals

    storage = Storage(tmp_path / "rs2.db")
    sigs = storage.recall_signals_for(["nonexistent_id"])
    assert sigs["nonexistent_id"] == RecallSignals(0.0, 0, 0)
