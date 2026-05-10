"""Qdrant vector backend for memgc storage.

v0.3.7 P8: Qdrant becomes the default vector backend (was sqlite-vec).
SQLite still owns the metadata + entity tables + FTS5 BM25; Qdrant
owns ONLY the dense-vector search step. The Storage class delegates
``search_vec`` and the per-insert vector upsert to this backend when
Qdrant credentials are present in the environment.

Configuration via env (loaded from repo-root ``.env``):
    QDRANT_URL=https://<cluster>.cloud.qdrant.io:6333
    QDRANT_API_KEY=<jwt>

Tests opt out of Qdrant by passing ``vec_backend="sqlite-vec"`` to
``Storage(...)``; that path keeps the original sqlite-vec virtual
table logic so unit tests don't depend on a network call.
"""

from __future__ import annotations

import hashlib
import os
import sys
from pathlib import Path
from typing import TYPE_CHECKING, Protocol

if TYPE_CHECKING:
    from qdrant_client import QdrantClient

from .schema import EMBEDDING_DIM


class VecBackend(Protocol):
    """Minimal backend contract Storage uses for dense-vector search."""

    def upsert(self, memory_id: str, embedding: list[float]) -> None: ...
    def delete(self, memory_id: str) -> None: ...
    def search(self, embedding: list[float], k: int) -> list[tuple[str, float]]: ...


def _collection_name_for(db_path: Path | str) -> str:
    """Derive a stable Qdrant collection name from a DB path.

    Different memgc DBs on disk get different Qdrant collections. We hash
    the absolute path so two installs of the same app don't collide.
    Collection name format: ``memgc_<hash8>``.
    """
    abs_path = str(Path(db_path).resolve())
    h = hashlib.sha1(abs_path.encode()).hexdigest()[:12]
    return f"memgc_{h}"


class QdrantVecBackend:
    """Qdrant-cloud-backed dense-vector backend.

    Lazily creates a per-DB-path collection on first instantiation.
    Falls back to in-process if QDRANT_URL/QDRANT_API_KEY are missing
    by raising — the caller (Storage) decides what to do on failure.
    """

    def __init__(
        self,
        url: str,
        api_key: str,
        collection_name: str,
        embedding_dim: int = EMBEDDING_DIM,
    ) -> None:
        from qdrant_client import QdrantClient
        from qdrant_client.models import Distance, VectorParams

        self._client: QdrantClient = QdrantClient(url=url, api_key=api_key)
        self._collection = collection_name
        if not self._client.collection_exists(collection_name):
            self._client.create_collection(
                collection_name=collection_name,
                vectors_config=VectorParams(
                    size=embedding_dim,
                    distance=Distance.COSINE,
                ),
            )

    def upsert(self, memory_id: str, embedding: list[float]) -> None:
        from qdrant_client.models import PointStruct

        self._client.upsert(
            collection_name=self._collection,
            points=[PointStruct(id=memory_id, vector=embedding)],
        )

    def delete(self, memory_id: str) -> None:
        from qdrant_client.models import PointIdsList

        self._client.delete(
            collection_name=self._collection,
            points_selector=PointIdsList(points=[memory_id]),
        )

    def search(self, embedding: list[float], k: int) -> list[tuple[str, float]]:
        # Cosine distance: 1 - similarity. Qdrant returns similarity scores
        # in [-1, 1]; we keep them as-is. Storage.search_vec ranks by score
        # descending (higher = better) for the JOIN+filter step.
        results = self._client.query_points(
            collection_name=self._collection,
            query=embedding,
            limit=k,
        ).points
        return [(str(p.id), float(p.score)) for p in results]


def make_backend_from_env(
    db_path: Path | str,
    *,
    explicit: str | None = None,
) -> VecBackend | None:
    """Resolve the vec backend to use for a given DB path.

    Returns:
        QdrantVecBackend if Qdrant credentials are present in env (or
        ``explicit="qdrant"``); ``None`` to signal Storage should fall
        back to the embedded sqlite-vec path. ``explicit="sqlite-vec"``
        forces None even if env vars are set (test override).
    """
    if explicit == "sqlite-vec":
        return None
    url = os.environ.get("QDRANT_URL")
    api_key = os.environ.get("QDRANT_API_KEY")
    if explicit == "qdrant":
        if not url or not api_key:
            raise RuntimeError(
                "vec_backend='qdrant' requested but QDRANT_URL / "
                "QDRANT_API_KEY missing from environment"
            )
    elif not (url and api_key):
        # No explicit choice and no env credentials: fall back to sqlite-vec.
        return None
    name = _collection_name_for(db_path)
    try:
        return QdrantVecBackend(url=url or "", api_key=api_key or "", collection_name=name)
    except Exception as exc:
        print(
            f"WARN: Qdrant backend init failed ({type(exc).__name__}: {exc}); "
            f"falling back to embedded sqlite-vec",
            file=sys.stderr,
        )
        return None
