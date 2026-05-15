"""memgc — agentic memory for production AI agents.

PRISM-based agentic search-and-answer (Analyzer + Selector⇔Adder + Generator
+ Verifier), calibrated decay, audit trail by version + lineage chain.

Public API (5 methods):
    MemGC.open(path)         — constructor
    mc.extract(messages)     — write memories
    mc.consolidate(messages) — YAML state snapshot
    mc.dreaming()            — GC pass (decay-based)
    mc.answer(question)      — agentic RAG, returns Answer(text, memories, ...)
"""

from .dream.score import ScoreWeights
from .dream.types import Dream, DreamError, DreamErrorType, DreamStats, PromotionGates
from .memgc import MemGC
from .schema import Answer, GateResult, HealthReport, Memory, MemoryExplanation, Status

__version__ = "0.4.0a1"  # 0.4 alpha — dreaming v1.0 orchestrator
__all__ = [
    "Answer",
    "Dream",
    "DreamError",
    "DreamErrorType",
    "DreamStats",
    "GateResult",
    "HealthReport",
    "MemGC",
    "Memory",
    "MemoryExplanation",
    "PromotionGates",
    "ScoreWeights",
    "Status",
]
