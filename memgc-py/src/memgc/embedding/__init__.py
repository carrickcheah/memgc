"""Embedding clients for memgc.

memgc supports multiple embedder implementations behind one Protocol so
callers can swap freely:

  - :class:`memgc.embedding.bge.BgeEmbedder` (default) — local
    sentence-transformers + ``BAAI/bge-m3``, 1024-d, free.
  - :class:`memgc.embedding.openai.Embedder` — Azure or OpenAI
    ``text-embedding-3-large``, 3072-d, paid API.

Pick by passing ``embedder=...`` to :meth:`MemGC.open`. The schema
constant ``EMBEDDING_DIM`` MUST match the embedder's output dimension —
swapping embedders requires re-ingesting the DB so vector rows align.
"""

from __future__ import annotations

from typing import Protocol


class Embedder(Protocol):
    """Structural contract every memgc embedder must satisfy.

    Both ``BgeEmbedder`` and the Azure / OpenAI ``Embedder`` class
    implement this without inheriting; mypy duck-types the property
    return in :class:`MemGC` against this Protocol.
    """

    def embed(self, texts: list[str]) -> list[list[float]]: ...

    def embed_one(self, text: str) -> list[float]: ...


__all__ = ["Embedder"]
