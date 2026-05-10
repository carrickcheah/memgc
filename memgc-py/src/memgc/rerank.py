"""Cross-encoder reranker for memgc.

After hybrid retrieval (vec + BM25 fused via RRF) returns a candidate pool,
we rerank each (query, memory) pair with a cross-encoder. Cross-encoders see
both texts together and capture deep semantic relevance — they catch matches
that embedding-based or lexical search miss.

Concrete LoCoMo example: for the question "How did Gina promote her store?",
embedding/BM25 retrieval surfaces memories with the literal word "promote",
while memories like "worked with a local artist on limited-edition pieces"
(a real promotion method) rank too low. The cross-encoder closes that gap by
encoding the query and memory together and scoring their semantic match.

Default model: ``cross-encoder/ms-marco-MiniLM-L-12-v2`` (~80MB, runs on CPU
in batched mode at ~100ms for a pool of 50 memories).
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Protocol

if TYPE_CHECKING:
    from .schema import Memory

DEFAULT_MODEL = "cross-encoder/ms-marco-MiniLM-L-12-v2"


class Reranker(Protocol):
    """BYO reranker contract. v0.3.7 P6: lets MemGC.__init__ type the
    ``reranker`` arg precisely instead of bare ``object``.
    """

    def rerank(
        self,
        query: str,
        memories: list[Memory],
        top_k: int,
    ) -> list[Memory]: ...


class CrossEncoderReranker:
    """Sentence-transformers cross-encoder, lazy-loaded on first use."""

    def __init__(
        self,
        model_name: str = DEFAULT_MODEL,
        batch_size: int = 32,
    ) -> None:
        from sentence_transformers import CrossEncoder

        self._model = CrossEncoder(model_name)
        self._batch_size = batch_size

    def rerank(
        self,
        query: str,
        memories: list[Memory],
        top_k: int,
    ) -> list[Memory]:
        """Re-sort ``memories`` by cross-encoder score against ``query``.

        Returns the top-``k`` memories by relevance. Stable for short pools
        (<=200 memories); for larger pools consider chunked processing.
        """
        if not memories or top_k <= 0:
            return []
        pairs = [[query, m.text] for m in memories]
        scores = self._model.predict(pairs, batch_size=self._batch_size)
        scored = sorted(
            zip(scores, memories, strict=True),
            key=lambda kv: float(kv[0]),
            reverse=True,
        )
        return [m for _, m in scored[:top_k]]
