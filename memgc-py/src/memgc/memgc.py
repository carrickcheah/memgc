"""Main MemGC class — public API surface.

Public methods (5):
    MemGC.open(path)            — constructor
    mc.extract(messages)        — write atomic facts
    mc.consolidate(messages)    — YAML state snapshot
    mc.dreaming(...)               — decay-based GC
    mc.answer(question)         — agentic RAG, returns ``Answer`` (text + evidence)

The retrieval primitive ``_recall()`` is private — use ``answer()`` for the
synthesized response and inspect ``answer.memories`` for the supporting
evidence.
"""

from __future__ import annotations

from pathlib import Path
from typing import TYPE_CHECKING

from .consolidate import consolidate as _consolidate
from .dream.score import ScoreWeights
from .dream.types import Dream, PromotionGates
from .embedding import Embedder
from .extract import extract as _extract
from .llm.azure_openai import AzureOpenAIClient
from .llm.base import LlmClient
from .schema import Answer, HealthReport, Memory, MemoryExplanation
from .storage import Storage

if TYPE_CHECKING:
    from .rerank import Reranker


class MemGC:
    """Self-hostable agentic memory.

    Construct with the classmethod ``open()``, not the bare ``__init__``.
    """

    def __init__(
        self,
        storage: Storage,
        embedder: Embedder | None = None,
        llm: LlmClient | None = None,
        reranker: Reranker | None = None,
        analyzer_llm: LlmClient | None = None,
        verifier_llm: LlmClient | None = None,
    ) -> None:
        self.storage = storage
        self.db_path = storage.db_path
        self._embedder = embedder
        self._llm = llm
        self._reranker = reranker
        # Per-stage LLM overrides — when None, fall back to ``llm``.
        # Used by PrismAgent._chat() to route the small JSON-shaped stages
        # (Analyzer + Verifier) to a cheaper/faster model while keeping
        # the heavy stages (Selector / Adder / Generator) on the default.
        self._analyzer_llm = analyzer_llm
        self._verifier_llm = verifier_llm

    @property
    def embedder(self) -> Embedder:
        """Lazy-load embedder on first use (default: local bge-m3 via
        sentence-transformers).

        Default since Fix #8: ``BgeEmbedder`` runs locally on M-series silicon
        via MPS (~5s model load, ~50ms per text after that), no API key
        required, no per-token cost. Output: 1024-d dense vectors.

        For Azure / OpenAI ``text-embedding-3-large`` (3072-d, paid API),
        pass ``embedder=Embedder.from_env()`` to ``MemGC.open()`` AND ensure
        ``schema.EMBEDDING_DIM`` is 3072 — which means re-ingesting DBs
        built under bge-m3.
        """
        if self._embedder is None:
            from .embedding.bge import BgeEmbedder

            self._embedder = BgeEmbedder()
        return self._embedder

    @property
    def llm(self) -> LlmClient:
        """Lazy-load Azure LLM client from repo-root .env on first use."""
        if self._llm is None:
            self._llm = AzureOpenAIClient.from_env()
        return self._llm

    @property
    def analyzer_llm(self) -> LlmClient:
        """LLM used for the Analyzer step. Falls back to ``self.llm`` when
        no override was injected via ``MemGC.open(analyzer_llm=...)``."""
        return self._analyzer_llm if self._analyzer_llm is not None else self.llm

    @property
    def verifier_llm(self) -> LlmClient:
        """LLM used for the Verifier step. Falls back to ``self.llm`` when
        no override was injected via ``MemGC.open(verifier_llm=...)``."""
        return self._verifier_llm if self._verifier_llm is not None else self.llm

    @property
    def reranker(self) -> Reranker:
        """Lazy-load cross-encoder reranker on first use.

        Default model: ``BAAI/bge-reranker-v2-m3`` — a retrieval-specialized
        cross-encoder that beats general-purpose LLMs at the (query, doc)
        scoring task while running ~10x faster (200-500ms on M-series
        silicon vs 5-10s for an LLM call), with no per-Q token cost.

        The model is downloaded once (~2.3GB) and cached at
        ``~/.cache/huggingface/``. Subsequent runs load from cache.

        For instruction-driven scoring or no-GPU environments, pass
        ``reranker=LlmReranker(llm)`` to ``MemGC.open()`` instead.
        """
        if self._reranker is None:
            from .rerank import CrossEncoderReranker

            self._reranker = CrossEncoderReranker()
        return self._reranker

    @classmethod
    def open(
        cls,
        path: str | Path,
        embedder: Embedder | None = None,
        llm: LlmClient | None = None,
        reranker: Reranker | None = None,
        analyzer_llm: LlmClient | None = None,
        verifier_llm: LlmClient | None = None,
    ) -> MemGC:
        """Open or create a memgc database at ``path``.

        ``analyzer_llm`` and ``verifier_llm`` are optional per-stage overrides
        for the small JSON-shaped Analyzer + Verifier calls — leave ``None``
        to use the same ``llm`` everywhere, or inject a cheaper/faster
        client (e.g. local Ollama) when only those stages should run on it.
        """
        return cls(
            storage=Storage(path),
            embedder=embedder,
            llm=llm,
            reranker=reranker,
            analyzer_llm=analyzer_llm,
            verifier_llm=verifier_llm,
        )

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
        session_id: str | None = None,
    ) -> list[str]:
        """Extract atomic memories from a transcript and persist the
        transcript + memories with provenance links.

        ``session_id`` is optional; if omitted, a UUID is generated. The
        session transcript is persisted alongside the extracted memories
        so future ``dreaming()`` calls can mine insights from the raw
        conversation.
        """
        return _extract(
            messages,
            self.llm,
            self.embedder,
            self.storage,
            session_date,
            session_id,
        )

    def consolidate(self, messages: list[dict[str, str]]) -> str:
        """Compress a conversation into a dense YAML AgentState snapshot."""
        return _consolidate(messages, self.llm)

    def dreaming(
        self,
        *,
        into: str | Path,
        instructions: str | None = None,
        sessions: list[str] | None = None,
        gates: PromotionGates | None = None,
        timeout_s: float = 600.0,
        diary_path: str | Path | None = None,
        verbose: bool = False,
        on_event: object = None,
        _experimental_weights: ScoreWeights | None = None,
    ) -> Dream:
        """Agentic dreaming pipeline — clone, score, cluster, judge, commit.

        Creates an output DB at ``into`` (the source DB is never mutated),
        runs the Light → REM → Deep pipeline, and writes a narrative diary.

        Args:
            into:                  Destination path for the output DB. Must not
                                   exist — raises DreamError(OUTPUT_PATH_BLOCKED)
                                   if it does.
            instructions:          Optional operator hint threaded into Judge +
                                   Insight prompts (domain context, preservation
                                   rules, etc.).
            sessions:              Extra session IDs to mine insights from, beyond
                                   those linked to candidate memories.
            gates:                 Multi-gate promotion criteria. Default:
                                   PromotionGates(min_score=0.10, min_recall=1,
                                   min_queries=1). A memory is archived only when
                                   ALL three gates fail.
            timeout_s:             Wall-clock timeout (default 600s).
            diary_path:            Where to write the Markdown diary. Defaults to
                                   ``<into>.diary.md``.
            verbose:               Print per-phase trace to stderr.
            on_event:              Optional callback(DreamEvent) for monitoring.
            _experimental_weights: Override the 6-component score weights
                                   (internal use / testing).

        Returns:
            Dream dataclass with status, stats, output_path, diary_path, error.
        """
        from .dream.orchestrator import dreaming as _dreaming_v1

        return _dreaming_v1(
            self,
            into=into,
            instructions=instructions,
            sessions=sessions,
            gates=gates,
            timeout_s=timeout_s,
            diary_path=diary_path,
            verbose=verbose,
            on_event=on_event,
            _experimental_weights=_experimental_weights,
        )

    def answer(
        self,
        question: str,
        *,
        k_pool: int = 100,
        n_iterations: int = 3,
        n_samples: int = 7,
        use_reranker: bool = True,
        verbose: bool = False,
        trace_path: str | Path | None = None,
    ) -> Answer:
        """Answer a question via the PRISM agentic loop.

        Pipeline: Analyzer -> entity-filtered recall -> Selector<->Adder x N
        -> Generator (N samples, self-consistency vote) -> Verifier.

        Returns an :class:`Answer` carrying:
            - ``.text``      : synthesized answer string
            - ``.memories``  : supporting evidence
            - ``.elapsed_s`` : wall-clock seconds
            - ``.tokens``    : ``{"input", "output"}`` LLM token usage

        ``str(answer)`` and ``f"{answer}"`` return ``.text`` directly.

        Args:
            question: The natural-language question.
            k_pool: Per-recall pool size.
            n_iterations: Selector⇔Adder iterations.
            n_samples: Generator self-consistency samples.
            use_reranker: Cross-encoder reranker on the candidate pool.
            verbose: Print per-step trace to stderr.
            trace_path: Dump full per-Q JSON trace.
        """
        from .agent import PrismAgent

        return PrismAgent(
            self,
            k_pool=k_pool,
            n_iterations=n_iterations,
            n_samples=n_samples,
            use_reranker=use_reranker,
            verbose=verbose,
            trace_path=trace_path,
        ).answer(question)

    def health(self, *, deep: bool = False, fix: bool = False) -> HealthReport:
        """Probe DB health. See ``memgc.health.health``."""
        from .health import health as _health

        return _health(self, deep=deep, fix=fix)

    def explain(self, selector: str) -> MemoryExplanation:
        """Explain a memory's score breakdown + gate evaluation.

        ``selector`` can be:
          - A UUID string (exact memory ID match)
          - A text substring (matches active memories whose text contains the string)
          - An entity name (matches memories tagged with that entity, case-insensitive)

        Returns a :class:`MemoryExplanation` with:
          - ``.memory``          : the matched Memory (or a placeholder on no match)
          - ``.score_components``: the 6-component decay scores
          - ``.weighted_score``  : the final weighted-sum score in [0, 1]
          - ``.gates``           : per-gate pass/fail breakdown
          - ``.would_archive``   : True when ALL three gates fail (= dreaming() would archive it)
          - ``.ambiguous``       : True when the selector matched multiple rows (substring/entity)
          - ``.related``         : the other matched rows when ambiguous
        """
        from .explain import explain as _explain

        return _explain(self, selector)

    def _recall(
        self,
        query: str,
        k: int = 50,
        *,
        speaker: str | None = None,
        entity_ids: list[int] | None = None,
        # Fix #4: default to 1-hop traversal. The style-vocab entities added
        # in entity.py (e.g. "contemporary", "ballet") only help when the
        # entity_edge graph is walked once to bridge Gina↔Contemporary,
        # turning "favorite style of dance" into a Gina-tagged memory hit.
        entity_hops: int = 1,
    ) -> list[Memory]:
        """Internal hybrid retrieval primitive (vec + BM25 fused via RRF).

        Public consumers should call ``answer()`` and read ``answer.memories``
        instead. This method is exposed under ``_`` for tests and the bench.

        ``entity_ids`` is the v0.3 entity-filter: when provided, the pool
        is narrowed to memories tagged with at least one of these entity
        ids before vec/BM25 fusion ranks them.

        ``entity_hops`` (v0.3.7 HyperRAG) expands ``entity_ids`` via the
        ``entity_edge`` graph by this many hops before filtering. Default
        is 0 (no expansion) — bench evidence (Q40/Q41) showed 1-hop
        dilutes the candidate pool with co-occurring entities (Gina,
        festival, dance studio) and pushes the lexically-correct memory
        below the Selector's cut. Pass entity_hops=1 explicitly when you
        want multi-hop bridging (e.g. "Jon's friend Gina's studio's
        flooring supplier").
        """
        if not query:
            return []
        if entity_ids and entity_hops > 0:
            entity_ids = self.storage.expand_entities_via_edges(
                entity_ids, hops=entity_hops
            )
        embedding = self.embedder.embed_one(query)
        ranked = self.storage.search_hybrid(
            embedding,
            query,
            k=k,
            speaker=speaker,
            entity_ids=entity_ids,
        )
        ids = [r[0] for r in ranked]
        # v1.0: log recall hits for relevance + diversity score components.
        # search_hybrid returns RRF-fused rank scores (not pure cosines); we
        # log them in the cosine column as a relevance proxy — the absolute
        # scale doesn't matter because dreaming()'s relevance component clamps
        # AVG(cosine) to [0, 1]. Logs ALL recalls including sub-question
        # expansions so diversity accumulates across every query the memory serves.
        self.storage.log_recall_batch(query, [(r[0], float(r[1])) for r in ranked])
        self.storage.touch_recall(ids)
        return self.storage.get_many_by_ids(ids)
