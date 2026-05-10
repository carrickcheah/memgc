"""Shared test fixtures and mocks.

Mocks satisfy the Embedder/LlmClient duck-typed interface without burning
API calls. Deterministic for reproducibility.
"""

from __future__ import annotations

import hashlib
import os
from collections.abc import Callable, Generator
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from memgc import MemGC
from memgc.llm.base import ChatMessage, ChatResponse
from memgc.schema import EMBEDDING_DIM


@pytest.fixture(autouse=True)
def _force_sqlite_vec_in_tests(monkeypatch: pytest.MonkeyPatch) -> None:
    """v0.3.7 P8: tests must not depend on Qdrant network calls.

    Even when the developer has QDRANT_URL/QDRANT_API_KEY in their
    environment (or in a loaded .env), strip them from os.environ for
    the duration of every test so Storage falls back to embedded
    sqlite-vec. End-to-end Qdrant validation lives in the bench script.
    """
    monkeypatch.delenv("QDRANT_URL", raising=False)
    monkeypatch.delenv("QDRANT_API_KEY", raising=False)
    # In case dotenv has already populated these, this also clears.
    os.environ.pop("QDRANT_URL", None)
    os.environ.pop("QDRANT_API_KEY", None)


class MockEmbedder:
    """Deterministic seed-from-text embedder for tests."""

    def embed(self, texts: list[str]) -> list[list[float]]:
        return [self.embed_one(t) for t in texts]

    def embed_one(self, text: str) -> list[float]:
        seed = int.from_bytes(hashlib.sha256(text.encode()).digest()[:4], "big")
        rng = np.random.default_rng(seed)
        v = rng.standard_normal(EMBEDDING_DIM).astype(np.float32)
        return (v / np.linalg.norm(v)).tolist()


class MockLlm:
    """Returns a canned response and records every call for assertions."""

    def __init__(
        self, response: str, *, input_tokens: int = 10, output_tokens: int = 20
    ) -> None:
        self._response = response
        self._input_tokens = input_tokens
        self._output_tokens = output_tokens
        self.calls: list[tuple[list[ChatMessage], dict[str, Any]]] = []

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Callable[[str], None] | None = None,
    ) -> ChatResponse:
        self.calls.append(
            (
                messages,
                {
                    "temperature": temperature,
                    "max_tokens": max_tokens,
                    "response_format": response_format,
                },
            )
        )
        if stream_cb is not None:
            stream_cb(self._response)
        return ChatResponse(
            content=self._response,
            input_tokens=self._input_tokens,
            output_tokens=self._output_tokens,
        )


class QueuedMockLlm:
    """Returns responses from a FIFO queue; raises if exhausted.

    Use this for multi-step agent tests (e.g. PRISM) where each LLM call
    must return a distinct response in a known order.
    """

    def __init__(self, responses: list[str]) -> None:
        self._queue = list(responses)
        self.calls: list[tuple[list[ChatMessage], dict[str, Any]]] = []

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Callable[[str], None] | None = None,
    ) -> ChatResponse:
        if not self._queue:
            raise RuntimeError(
                f"QueuedMockLlm exhausted at call #{len(self.calls) + 1}; "
                f"latest prompt starts with: {messages[0].content[:120]!r}"
            )
        response = self._queue.pop(0)
        self.calls.append(
            (
                messages,
                {
                    "temperature": temperature,
                    "max_tokens": max_tokens,
                    "response_format": response_format,
                },
            )
        )
        if stream_cb is not None:
            stream_cb(response)
        return ChatResponse(content=response, input_tokens=10, output_tokens=20)


@pytest.fixture
def mc(tmp_path: Path) -> Generator[MemGC, None, None]:
    instance = MemGC.open(
        tmp_path / "test.db",
        embedder=MockEmbedder(),  # type: ignore[arg-type]
    )
    try:
        yield instance
    finally:
        instance.close()
