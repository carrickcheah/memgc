"""Rerankers for memgc.

After hybrid retrieval (vec + BM25 fused via RRF) returns a candidate pool,
the reranker re-sorts (query, memory) pairs by deep semantic relevance —
catching matches that embedding-based or lexical search miss.

Two implementations:

1. ``CrossEncoderReranker`` (default) — sentence-transformers cross-encoder
   pre-loaded with ``BAAI/bge-reranker-v2-m3`` (568M params, ~2.3GB
   one-time download cached at ``~/.cache/huggingface/``). Multilingual,
   top of MTEB-Rerank, free local inference (~200-500ms per rerank on
   M-series silicon via MPS). The default per CLAUDE.md "power first"
   rule for retrieval-specialized tasks: a model trained on millions
   of (query, doc) pairs beats a general-purpose LLM at this one task.

2. ``LlmReranker`` (opt-in) — uses your ``LlmClient`` (e.g. Azure GPT-5.5)
   to score the pool in ONE batched JSON-mode call. Slower (~5-10s) and
   costs tokens but useful when no GPU/CPU is available locally OR when
   you want instruction-following nuance ("score 7-10 if directly
   answers"). Pass ``reranker=LlmReranker(llm)`` to ``MemGC.open()``.

Concrete LoCoMo example: for "How did Gina promote her store?",
embedding/BM25 surfaces memories with the literal word "promote", while
memories like "worked with a local artist on limited-edition pieces"
(a real promotion method) rank too low. The cross-encoder closes that
gap by encoding the (query, memory) pair together and scoring deep
semantic relevance, not lexical overlap.
"""

from __future__ import annotations

import json
import sys
from typing import TYPE_CHECKING, Protocol

from .llm.base import ChatMessage
from .prompts import RERANK_PROMPT

if TYPE_CHECKING:
    from .llm.base import LlmClient
    from .schema import Memory

DEFAULT_MODEL = "BAAI/bge-reranker-v2-m3"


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


class LlmReranker:
    """LLM-based reranker — scores the entire pool in ONE call.

    Single LLM call per rerank, JSON-mode response. The model sees every
    candidate's full text + speaker + date alongside the question and
    returns an integer 0-10 relevance score per index. Top-k is taken
    after sorting by score descending; original order is the tie-breaker.

    On any parse / API failure the fallback is to return the first
    ``top_k`` memories in their input order — never starves the pool.
    """

    def __init__(self, llm: LlmClient) -> None:
        self._llm = llm

    def rerank(
        self,
        query: str,
        memories: list[Memory],
        top_k: int,
    ) -> list[Memory]:
        if not memories or top_k <= 0:
            return []
        if len(memories) <= top_k:
            return list(memories)

        lines = [
            f"[{i}] speaker={m.speaker or 'unknown'} | "
            f"date={m.date or 'unknown'} | {m.text}"
            for i, m in enumerate(memories)
        ]
        prompt = RERANK_PROMPT.format(
            query=query,
            memories="\n".join(lines),
            n=len(memories),
        )
        try:
            response = self._llm.chat(
                [ChatMessage(role="user", content=prompt)],
                response_format={"type": "json_object"},
            )
            parsed = json.loads(response.content)
        except Exception as exc:
            print(
                f"  [reranker] WARN: LlmReranker failed ({type(exc).__name__}: "
                f"{exc}); returning input order top-{top_k}",
                file=sys.stderr,
            )
            return list(memories[:top_k])

        scored_items = parsed.get("scores", [])
        if not isinstance(scored_items, list):
            print(
                "  [reranker] WARN: LlmReranker JSON had non-list 'scores'; "
                f"returning input order top-{top_k}",
                file=sys.stderr,
            )
            return list(memories[:top_k])

        scores: dict[int, float] = {}
        for item in scored_items:
            if not isinstance(item, dict):
                continue
            try:
                idx = int(item["index"])
                score = float(item["score"])
            except (KeyError, TypeError, ValueError):
                continue
            if 0 <= idx < len(memories):
                scores[idx] = score

        # Stable sort: ties keep original order (Python's sort is stable;
        # use the negative score as primary key, original index as fallback).
        ranked_indices = sorted(
            range(len(memories)),
            key=lambda i: (-scores.get(i, 0.0), i),
        )
        return [memories[i] for i in ranked_indices[:top_k]]


class CrossEncoderReranker:
    """Sentence-transformers cross-encoder, lazy-loaded on first use."""

    def __init__(
        self,
        model_name: str = DEFAULT_MODEL,
        batch_size: int = 32,
    ) -> None:
        try:
            from sentence_transformers import CrossEncoder
        except ImportError as e:
            raise ImportError(
                "CrossEncoderReranker requires sentence-transformers. "
                "Install the local profile:\n"
                "    uv add 'memgc[local]'\n"
                "Or inject a different reranker (e.g. LlmReranker) "
                "via MemGC.open(reranker=...)."
            ) from e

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
