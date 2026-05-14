"""memgc — agentic memory for production AI agents.

PRISM-based agentic search-and-answer (Analyzer + Selector⇔Adder + Generator
+ Verifier), calibrated decay, audit trail by version + lineage chain.

Public API (5 methods):
    MemGC.open(path)         — constructor
    mc.extract(messages)     — write memories
    mc.consolidate(messages) — YAML state snapshot
    mc.dreaming()               — GC pass (decay-based)
    mc.answer(question)      — agentic RAG, returns Answer(text, memories, ...)
"""

from .dreaming import DEFAULT_HALF_LIFE_DAYS, DEFAULT_THRESHOLD, ScoreWeights
from .memgc import MemGC
from .schema import Answer, DreamStats, Memory, Status

__version__ = "0.4.0a1"  # 0.4 alpha — commit 2 of dreaming-full rollout
__all__ = [
    "DEFAULT_HALF_LIFE_DAYS",
    "DEFAULT_THRESHOLD",
    "Answer",
    "DreamStats",
    "MemGC",
    "Memory",
    "ScoreWeights",
    "Status",
]
