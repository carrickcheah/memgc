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
