"""Tests for the cross-encoder reranker.

We mock the underlying `sentence_transformers.CrossEncoder` so tests run
without downloading an ~80 MB model. The Reranker Protocol is also exercised
by injecting a hand-rolled fake into MemGC.
"""

from __future__ import annotations

from pathlib import Path
from unittest.mock import patch

import pytest

from memgc import Memory
from memgc.rerank import DEFAULT_MODEL, CrossEncoderReranker, Reranker
from memgc.schema import EMBEDDING_DIM


def _mem(mem_id: str, text: str) -> Memory:
    return Memory(
        id=mem_id,
        text=text,
        speaker="Jon",
        hash=f"h-{mem_id}",
        embedding=[0.0] * EMBEDDING_DIM,
    )


def test_default_model_constant() -> None:
    # Fix #7 follow-up: cross-encoder default flipped from ms-marco-MiniLM
    # to BAAI/bge-reranker-v2-m3 — retrieval-specialized model that beats
    # general LLMs at the (query, doc) scoring task while running ~10x
    # faster than LlmReranker on M-series silicon.
    assert DEFAULT_MODEL == "BAAI/bge-reranker-v2-m3"


def test_rerank_sorts_by_descending_score() -> None:
    # CrossEncoder.predict returns a numpy-like array; a list is fine for the
    # zip in `rerank` since we only need indexing + iteration.
    with patch("sentence_transformers.CrossEncoder") as ce_cls:
        instance = ce_cls.return_value
        instance.predict.return_value = [0.1, 0.9, 0.5]
        reranker = CrossEncoderReranker()
        memories = [_mem("a", "low"), _mem("b", "high"), _mem("c", "mid")]
        out = reranker.rerank("query", memories, top_k=3)
        assert [m.id for m in out] == ["b", "c", "a"]


def test_rerank_returns_top_k_only() -> None:
    with patch("sentence_transformers.CrossEncoder") as ce_cls:
        ce_cls.return_value.predict.return_value = [0.1, 0.9, 0.5, 0.7]
        reranker = CrossEncoderReranker()
        memories = [_mem(c, c) for c in "abcd"]
        out = reranker.rerank("q", memories, top_k=2)
        assert [m.id for m in out] == ["b", "d"]


def test_rerank_empty_inputs_short_circuit() -> None:
    with patch("sentence_transformers.CrossEncoder") as ce_cls:
        reranker = CrossEncoderReranker()
        assert reranker.rerank("q", [], top_k=10) == []
        assert reranker.rerank("q", [_mem("a", "x")], top_k=0) == []
        # predict() must not have been called for short-circuit paths.
        ce_cls.return_value.predict.assert_not_called()


def test_lazy_import_at_construction() -> None:
    # The sentence_transformers import is inside __init__, not at module top.
    # This means simply importing memgc.rerank does NOT require the package.
    with patch("sentence_transformers.CrossEncoder") as ce_cls:
        CrossEncoderReranker(model_name="custom-model", batch_size=8)
        ce_cls.assert_called_once_with("custom-model")


class _FakeReranker:
    """Hand-rolled Reranker satisfying the Protocol — reverses memory order."""

    def __init__(self) -> None:
        self.calls: list[tuple[str, int]] = []

    def rerank(
        self, query: str, memories: list[Memory], top_k: int
    ) -> list[Memory]:
        self.calls.append((query, top_k))
        return list(reversed(memories))[:top_k]


def test_protocol_compatibility_isinstance_check() -> None:
    # Reranker is a runtime-checkable Protocol-style ABC for typing; we don't
    # decorate with @runtime_checkable, but structural conformance is what
    # MemGC.__init__ relies on. The fake passes mypy by shape.
    fake = _FakeReranker()
    # If Reranker were @runtime_checkable, we'd assert isinstance here.
    # Without it, we verify the structural contract by calling the method.
    assert hasattr(fake, "rerank")
    assert callable(fake.rerank)
    out = fake.rerank("q", [_mem("a", "x"), _mem("b", "y")], top_k=2)
    assert [m.id for m in out] == ["b", "a"]


def test_byo_reranker_via_memgc_constructor(tmp_path: Path) -> None:
    """A BYO reranker injected at MemGC.open() short-circuits lazy load."""
    from memgc import MemGC

    from .conftest import MockEmbedder

    fake = _FakeReranker()
    mc = MemGC.open(
        tmp_path / "byo.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
        reranker=fake,  # type: ignore[arg-type]
    )
    try:
        # Accessing the property must return the BYO instance, not lazy-load
        # CrossEncoderReranker (which would try to download the model).
        assert mc.reranker is fake
    finally:
        mc.close()


def test_unused_imports() -> None:
    # Reranker Protocol must be importable from package surface for typing.
    assert Reranker is not None
    assert pytest is not None  # silence ruff F401 in case
