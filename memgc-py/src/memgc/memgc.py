"""Main MemGC class — public API surface.

Public methods (5):
    MemGC.open(path)            — constructor
    mc.extract(messages)        — write atomic facts
    mc.consolidate(messages)    — YAML state snapshot
    mc.sweep(...)               — decay-based GC
    mc.answer(question)         — agentic RAG, returns ``Answer`` (text + evidence)

The retrieval primitive ``_recall()`` is private — use ``answer()`` for the
synthesized response and inspect ``answer.memories`` for the supporting
evidence.
"""

from __future__ import annotations

import re
import time
from pathlib import Path
from typing import Literal

from .agent.prompts import ANSWER_PROMPT
from .consolidate import consolidate as _consolidate
from .embedding.openai import Embedder
from .extract import extract as _extract
from .llm.azure_openai import AzureOpenAIClient
from .llm.base import ChatMessage, LlmClient
from .schema import Answer, Memory
from .storage import Storage
from .sweep import DEFAULT_HALF_LIFE_DAYS, DEFAULT_THRESHOLD
from .sweep import sweep as _sweep

# Conservative router — defaults to agentic when in doubt to protect accuracy.
_FAST_PATTERNS = re.compile(
    r"^(did|does|do|has|have|is|are|was|were|can|could|will|would)\s+",
    re.IGNORECASE,
)
_AGENTIC_SIGNALS = re.compile(
    r"\b("
    r"in\s+common|both|compare|each|all|ideal|recommend|"
    r"how\s+(?:long|many|did)|when\s+did|list|"
    r"why\s+(?:did|does)|what\s+do\s+\w+\s+and"
    r")\b",
    re.IGNORECASE,
)


def _format_evidence(memories: list[Memory]) -> str:
    if not memories:
        return "(no memories)"
    return "\n".join(
        f"{m.id} | speaker={m.speaker or 'unknown'} | "
        f"date={m.date or 'unknown'} | {m.text}"
        for m in memories
    )


class MemGC:
    """Self-hostable agentic memory.

    Construct with the classmethod ``open()``, not the bare ``__init__``.
    """

    def __init__(
        self,
        storage: Storage,
        embedder: Embedder | None = None,
        llm: LlmClient | None = None,
    ) -> None:
        self.storage = storage
        self.db_path = storage.db_path
        self._embedder = embedder
        self._llm = llm

    @property
    def embedder(self) -> Embedder:
        """Lazy-load embedder from rust-now/.env on first use (BYO via constructor)."""
        if self._embedder is None:
            self._embedder = Embedder.from_env()
        return self._embedder

    @property
    def llm(self) -> LlmClient:
        """Lazy-load Azure LLM client from rust-now/.env on first use."""
        if self._llm is None:
            self._llm = AzureOpenAIClient.from_env()
        return self._llm

    @classmethod
    def open(
        cls,
        path: str | Path,
        embedder: Embedder | None = None,
        llm: LlmClient | None = None,
    ) -> MemGC:
        """Open or create a memgc database at ``path``."""
        return cls(storage=Storage(path), embedder=embedder, llm=llm)

    def close(self) -> None:
        self.storage.close()

    def __enter__(self) -> MemGC:
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    def extract(
        self,
        messages: list[dict[str, str]],
        session_date: str | None = None,
    ) -> list[str]:
        """Extract atomic memories from a transcript and store them."""
        return _extract(messages, self.llm, self.embedder, self.storage, session_date)

    def consolidate(self, messages: list[dict[str, str]]) -> str:
        """Compress a conversation into a dense YAML AgentState snapshot."""
        return _consolidate(messages, self.llm)

    def sweep(
        self,
        threshold: float = DEFAULT_THRESHOLD,
        half_life_days: float = DEFAULT_HALF_LIFE_DAYS,
    ) -> int:
        """Decay-score every active memory and archive cold rows."""
        return _sweep(self.storage, threshold=threshold, half_life_days=half_life_days)

    def answer(
        self,
        question: str,
        *,
        mode: Literal["fast", "agentic", "auto"] = "auto",
        k_pool: int = 20,
        n_iterations: int = 3,
        verbose: bool = False,
        trace_path: str | Path | None = None,
    ) -> Answer:
        """Answer a question — auto-routes simple → fast / complex → agentic.

        Returns an :class:`Answer` carrying:
            - ``.text``      : the synthesized answer string
            - ``.memories``  : the supporting evidence
            - ``.mode``      : which path produced the answer
            - ``.elapsed_s`` : wall-clock time
            - ``.tokens``    : ``{"input", "output"}`` LLM token usage

        ``str(answer)`` and ``f"{answer}"`` return ``.text`` directly.

        Modes:
            ``"fast"``    — 1 LLM call, ~5s, cheap. Good for Yes/No and
                            single-fact lookups.
            ``"agentic"`` — full PRISM loop (8-9 LLM calls, ~80s). Good for
                            multi-hop synthesis.
            ``"auto"``    — heuristic-routed (default). Conservative: defaults
                            to agentic when in doubt.

        Args:
            question: The natural-language question.
            mode: Which path to take (default ``"auto"``).
            k_pool: Per-recall pool size (agentic only).
            n_iterations: Selector⇔Adder iterations (agentic only).
            verbose: Print per-step trace to stderr.
            trace_path: Dump full per-Q JSON trace.
        """
        resolved = self._resolve_mode(question, mode)
        if resolved == "fast":
            return self._fast_answer(question)

        from .agent import PrismAgent

        return PrismAgent(
            self,
            k_pool=k_pool,
            n_iterations=n_iterations,
            verbose=verbose,
            trace_path=trace_path,
        ).answer(question)

    @staticmethod
    def _resolve_mode(
        question: str, mode: Literal["fast", "agentic", "auto"]
    ) -> Literal["fast", "agentic"]:
        if mode != "auto":
            return mode
        q = question.strip()
        if not q:
            return "agentic"
        if _AGENTIC_SIGNALS.search(q):
            return "agentic"
        if _FAST_PATTERNS.match(q):
            return "fast"
        return "agentic"  # safe default

    def _fast_answer(self, question: str) -> Answer:
        """Cheap path: single recall + single generator LLM call."""
        t0 = time.time()
        if not question.strip():
            return Answer(text="Not Answerable", elapsed_s=time.time() - t0)

        memories = self._recall(question, k=10)
        if not memories:
            return Answer(
                text="Not Answerable",
                memories=[],
                mode="fast",
                elapsed_s=time.time() - t0,
            )

        prompt = ANSWER_PROMPT.format(
            question=question, evidence=_format_evidence(memories)
        )
        response = self.llm.chat([ChatMessage(role="user", content=prompt)])
        text = response.content.strip() or "Not Answerable"
        return Answer(
            text=text,
            memories=memories,
            mode="fast",
            elapsed_s=time.time() - t0,
            tokens={"input": response.input_tokens, "output": response.output_tokens},
        )

    def _recall(
        self,
        query: str,
        k: int = 50,
        *,
        speaker: str | None = None,
    ) -> list[Memory]:
        """Internal hybrid retrieval primitive (vec + BM25 fused via RRF).

        Public consumers should call ``answer()`` and read ``answer.memories``
        instead. This method is exposed under ``_`` for tests and the bench.
        """
        if not query:
            return []
        embedding = self.embedder.embed_one(query)
        ranked = self.storage.search_hybrid(embedding, query, k=k, speaker=speaker)
        ids = [r[0] for r in ranked]
        self.storage.touch_recall(ids)
        return self.storage.get_many_by_ids(ids)
