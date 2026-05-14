"""memgc — agentic memory for production AI agents.

PRISM-based agentic search-and-answer (Analyzer + Selector⇔Adder + Generator
+ Verifier), calibrated decay, audit trail by version + lineage chain.

Public API (5 methods):
    MemGC.open(path)         — constructor
    mc.extract(messages)     — write memories
    mc.consolidate(messages) — YAML state snapshot
    mc.sweep()               — GC pass (decay-based)
    mc.answer(question)      — agentic RAG, returns Answer(text, memories, ...)
"""

from .memgc import MemGC
from .schema import Answer, Memory, Status, SweepStats
from .sweep import DEFAULT_HALF_LIFE_DAYS, DEFAULT_THRESHOLD, ScoreWeights

__version__ = "0.4.0a1"  # 0.4 alpha — commit 2 of sweep-full rollout
__all__ = [
    "DEFAULT_HALF_LIFE_DAYS",
    "DEFAULT_THRESHOLD",
    "Answer",
    "MemGC",
    "Memory",
    "ScoreWeights",
    "Status",
    "SweepStats",
]
