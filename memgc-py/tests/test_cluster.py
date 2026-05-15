"""Phase 3 clustering tests — entity overlap + embedding cosine union-find."""

from __future__ import annotations

from memgc.dream.cluster import cluster_candidates
from memgc.schema import Memory


def _mk_mem(mid: str, embedding: list[float]) -> Memory:
    return Memory(id=mid, text=f"text-{mid}", embedding=embedding)


def test_cluster_singletons_when_no_shared_entities_no_cosine_overlap() -> None:
    """3 memories with no shared entities and orthogonal embeddings → 3 singletons."""
    mems = [
        _mk_mem("a", [1.0, 0.0]),
        _mk_mem("b", [0.0, 1.0]),
        _mk_mem("c", [0.0, 0.0]),
    ]
    entity_links = {"a": {1}, "b": {2}, "c": {3}}
    clusters = cluster_candidates(mems, entity_links, cos_threshold=0.85)
    assert len(clusters) == 3
    assert all(len(c.memory_ids) == 1 for c in clusters)


def test_cluster_joins_by_shared_entity_overlap_two() -> None:
    """Two memories sharing 2+ entities form one cluster."""
    mems = [_mk_mem("a", [0.0, 0.0]), _mk_mem("b", [0.0, 0.0])]
    entity_links = {"a": {1, 2, 3}, "b": {1, 2}}  # 2 overlap
    clusters = cluster_candidates(mems, entity_links, cos_threshold=0.85)
    assert len(clusters) == 1
    assert clusters[0].memory_ids == {"a", "b"}


def test_cluster_does_not_join_for_single_shared_entity() -> None:
    """Single shared entity is below default min_shared_entities=2 — no join."""
    mems = [_mk_mem("a", [0.0, 0.0]), _mk_mem("b", [0.0, 0.0])]
    entity_links = {"a": {1}, "b": {1}}
    clusters = cluster_candidates(mems, entity_links, cos_threshold=0.85)
    assert len(clusters) == 2


def test_cluster_joins_by_cosine_above_threshold() -> None:
    """Two memories with cosine >= 0.85 join even without entity overlap."""
    e1 = [1.0, 0.0]
    e2 = [0.97, 0.243]  # cosine ~ 0.97
    mems = [_mk_mem("a", e1), _mk_mem("b", e2)]
    entity_links = {"a": set(), "b": set()}
    clusters = cluster_candidates(mems, entity_links, cos_threshold=0.85)
    assert len(clusters) == 1


def test_cluster_does_not_join_below_cosine_threshold() -> None:
    """Cosine 0.5 is below default 0.85 — no join."""
    e1 = [1.0, 0.0]
    e2 = [0.5, 0.866]
    mems = [_mk_mem("a", e1), _mk_mem("b", e2)]
    entity_links = {"a": set(), "b": set()}
    clusters = cluster_candidates(mems, entity_links, cos_threshold=0.85)
    assert len(clusters) == 2


def test_cluster_transitive_via_entity_overlap_then_cosine() -> None:
    """a-b share entities, b-c high cosine → {a, b, c} forms one cluster."""
    mems = [
        _mk_mem("a", [1.0, 0.0]),
        _mk_mem("b", [1.0, 0.0]),
        _mk_mem("c", [0.99, 0.14]),
    ]
    entity_links = {"a": {1, 2}, "b": {1, 2}, "c": set()}
    clusters = cluster_candidates(mems, entity_links, cos_threshold=0.85)
    assert len(clusters) == 1
    assert clusters[0].memory_ids == {"a", "b", "c"}


def test_cluster_empty_input_returns_empty_list() -> None:
    assert cluster_candidates([], {}, cos_threshold=0.85) == []


def test_cluster_missing_embeddings_does_not_crash() -> None:
    """A memory with embedding=None should still cluster by entity overlap."""
    a = Memory(id="a", text="x", embedding=None)
    b = Memory(id="b", text="y", embedding=None)
    clusters = cluster_candidates(
        [a, b], {"a": {1, 2}, "b": {1, 2}}, cos_threshold=0.85,
    )
    assert len(clusters) == 1
