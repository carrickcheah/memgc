"""Phase 3 — group cold candidates into clusters for the LLM Judge.

Clustering axes:
  A. Entity overlap (>= 2 shared entities) — set intersection
  B. Embedding cosine (>= 0.85) — numpy pairwise on already-loaded embeddings

Output: K disjoint clusters via connected-components / union-find on the
union graph.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from ..schema import Memory


@dataclass(frozen=True)
class Cluster:
    cluster_id: int
    memory_ids: set[str]

    def size(self) -> int:
        return len(self.memory_ids)


def _entity_overlap(a: set[int], b: set[int], min_shared: int = 2) -> bool:
    return len(a & b) >= min_shared


def _cosine(a: np.ndarray, b: np.ndarray) -> float:
    na = float(np.linalg.norm(a))
    nb = float(np.linalg.norm(b))
    if na == 0.0 or nb == 0.0:
        return 0.0
    return float(np.dot(a, b) / (na * nb))


def cluster_candidates(
    memories: list[Memory],
    entity_links: dict[str, set[int]],
    cos_threshold: float = 0.85,
    min_shared_entities: int = 2,
) -> list[Cluster]:
    """Group candidate memories by entity overlap OR embedding cosine.

    Returns disjoint clusters via union-find on the edge set.
    Singletons (no joins) are returned as size-1 clusters.

    ``entity_links`` is a map memory_id -> set of entity_ids tagged on that
    memory (the values come from a JOIN against memory_entity).
    """
    n = len(memories)
    if n == 0:
        return []

    # Union-find for connected-components
    parent = list(range(n))

    def find(x: int) -> int:
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    def union(a: int, b: int) -> None:
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[ra] = rb

    # Embeddings as numpy for cosine (or None if memory has no embedding)
    embs: list[np.ndarray | None] = [
        np.asarray(m.embedding, dtype=np.float32) if m.embedding else None
        for m in memories
    ]

    for i in range(n):
        a_ents = entity_links.get(memories[i].id, set())
        for j in range(i + 1, n):
            b_ents = entity_links.get(memories[j].id, set())
            # Axis A: entity overlap (cheaper); Axis B: embedding cosine
            ei, ej = embs[i], embs[j]
            cos_join = (
                ei is not None
                and ej is not None
                and _cosine(ei, ej) >= cos_threshold
            )
            if _entity_overlap(a_ents, b_ents, min_shared_entities) or cos_join:
                union(i, j)

    groups: dict[int, set[str]] = {}
    for i, m in enumerate(memories):
        root = find(i)
        groups.setdefault(root, set()).add(m.id)
    return [
        Cluster(cluster_id=cid, memory_ids=members)
        for cid, members in enumerate(groups.values())
    ]
