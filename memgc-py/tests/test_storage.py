"""Storage layer tests — sqlite-vec + FTS5 + RRF hybrid."""

from __future__ import annotations

import sqlite3
from pathlib import Path

import numpy as np
import pytest

from memgc.schema import EMBEDDING_DIM, Memory
from memgc.storage import Storage


def _fake_embedding(seed: int) -> list[float]:
    """Deterministic unit-normalized 3072-d vector for tests."""
    rng = np.random.default_rng(seed)
    v = rng.standard_normal(EMBEDDING_DIM).astype(np.float32)
    return (v / np.linalg.norm(v)).tolist()


@pytest.fixture
def storage(tmp_path: Path) -> Storage:
    s = Storage(tmp_path / "test.db")
    yield s
    s.close()


def test_insert_and_get_by_id(storage: Storage) -> None:
    m = Memory(
        text="Caroline likes hiking",
        speaker="Caroline",
        date="2023-04-01",
        embedding=_fake_embedding(seed=1),
    )
    storage.insert(m)

    got = storage.get_by_id(m.id)
    assert got is not None
    assert got.text == "Caroline likes hiking"
    assert got.speaker == "Caroline"
    assert got.date == "2023-04-01"
    assert got.status == "active"
    assert got.version == 1
    assert got.lineage_id == m.id
    assert got.hash == m.hash


def test_vec_search_returns_self_first(storage: Storage) -> None:
    e1 = _fake_embedding(seed=1)
    e2 = _fake_embedding(seed=2)
    m1 = Memory(text="alpha", embedding=e1)
    m2 = Memory(text="beta", embedding=e2)
    storage.insert(m1)
    storage.insert(m2)

    results = storage.search_vec(e1, k=2)
    assert len(results) == 2
    assert results[0][0] == m1.id  # query == m1's embedding → m1 is closest


def test_bm25_search_keyword_match(storage: Storage) -> None:
    e = _fake_embedding(seed=0)
    m1 = Memory(text="apple banana cherry", embedding=e)
    m2 = Memory(text="dog elephant fox", embedding=_fake_embedding(seed=1))
    storage.insert(m1)
    storage.insert(m2)

    results = storage.search_bm25("apple", k=10)
    assert len(results) == 1
    assert results[0][0] == m1.id


def test_hybrid_rrf_fuses_both(storage: Storage) -> None:
    e1 = _fake_embedding(seed=1)
    e2 = _fake_embedding(seed=2)
    m1 = Memory(text="apple banana cherry", embedding=e1)
    m2 = Memory(text="dog elephant fox", embedding=e2)
    storage.insert(m1)
    storage.insert(m2)

    # Query with m2's embedding + m1's keyword → both should appear,
    # but RRF averages ranks; m1 is BM25 rank 1, m2 is vec rank 1.
    results = storage.search_hybrid(query_embedding=e2, query_text="apple", k=2)
    ids = {r[0] for r in results}
    assert ids == {m1.id, m2.id}


def test_dedup_by_hash_unique(storage: Storage) -> None:
    e = _fake_embedding(seed=0)
    m1 = Memory(text="duplicate fact", embedding=e)
    m2 = Memory(text="duplicate fact", embedding=e)  # same text → same hash
    storage.insert(m1)
    with pytest.raises(sqlite3.IntegrityError):
        storage.insert(m2)


def test_archive_excludes_from_search(storage: Storage) -> None:
    e1 = _fake_embedding(seed=1)
    e2 = _fake_embedding(seed=2)
    m1 = Memory(text="active item", embedding=e1)
    m2 = Memory(text="archived item", embedding=e2)
    storage.insert(m1)
    storage.insert(m2)

    storage.archive(m2.id)

    bm25 = storage.search_bm25("item", k=10)
    assert {r[0] for r in bm25} == {m1.id}

    vec = storage.search_vec(e2, k=10)
    assert {r[0] for r in vec} == {m1.id}

    # get_by_id still works on archived (audit trail intact)
    archived = storage.get_by_id(m2.id)
    assert archived is not None
    assert archived.status == "archived"


def test_touch_recall_increments_count(storage: Storage) -> None:
    m = Memory(text="recallable", embedding=_fake_embedding(seed=3))
    storage.insert(m)

    storage.touch_recall([m.id])
    storage.touch_recall([m.id])

    got = storage.get_by_id(m.id)
    assert got is not None
    assert got.recall_count == 2
    assert got.last_recalled_at is not None


# ---- v0.4.0 commit 4: storage helpers for the new scored dreaming ----


def test_archive_many_batches(storage: Storage) -> None:
    """archive_many flips status on all given ids in one transaction."""
    ids: list[str] = []
    for i in range(5):
        m = Memory(text=f"item {i}", embedding=_fake_embedding(seed=10 + i))
        storage.insert(m)
        ids.append(m.id)

    # Archive 3 of the 5 in one call.
    storage.archive_many(ids[:3])
    active = {m.id for m in storage.list_active()}
    assert active == set(ids[3:])
    # The archived three still exist with status='archived'.
    for archived_id in ids[:3]:
        row = storage.get_by_id(archived_id)
        assert row is not None
        assert row.status == "archived"


def test_archive_many_empty_is_noop(storage: Storage) -> None:
    """Passing an empty list does nothing — no error, no commit."""
    m = Memory(text="lone fact", embedding=_fake_embedding(seed=99))
    storage.insert(m)
    storage.archive_many([])
    active = storage.list_active()
    assert len(active) == 1
    assert active[0].status == "active"


def test_entity_counts_for_batches_join(storage: Storage) -> None:
    """entity_counts_for returns {memory_id: count} for linked entities."""
    e1 = _fake_embedding(seed=20)
    e2 = _fake_embedding(seed=21)
    e3 = _fake_embedding(seed=22)
    m1 = Memory(text="alpha", embedding=e1)
    m2 = Memory(text="beta", embedding=e2)
    m3 = Memory(text="gamma", embedding=e3)
    storage.insert(m1, entities=[("Alice", "person"), ("Bob", "person")])
    storage.insert(m2, entities=[("Charlie", "person")])
    storage.insert(m3)  # no entities

    counts = storage.entity_counts_for([m1.id, m2.id, m3.id])
    assert counts[m1.id] == 2
    assert counts[m2.id] == 1
    # m3 has no linked entities → missing from the dict (caller defaults to 0).
    assert m3.id not in counts


def test_entity_counts_for_empty_input_returns_empty(storage: Storage) -> None:
    """No memory IDs → no query, empty dict."""
    assert storage.entity_counts_for([]) == {}
