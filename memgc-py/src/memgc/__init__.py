"""MemGC — self-hostable agentic memory.

Public API:
    MemGC.open(path)             — open or create a database
    mc.extract(messages)         — write atomic facts from a transcript
    mc.consolidate(messages)     — compress a conversation to YAML
    mc.dreaming(into=path, ...)  — agentic decay GC; returns Dream
    mc.answer(question)          — PRISM agentic search; returns Answer

Introspection:
    mc.explain(selector)         — per-memory score + gate breakdown
    mc.health(deep=, fix=)       — DB health probe
"""

from .dream.score import ScoreWeights
from .dream.types import Dream, DreamError, DreamErrorType, DreamEvent, DreamStats, PromotionGates
from .memgc import MemGC
from .schema import (
    Answer,
    GateResult,
    HealthReport,
    Memory,
    MemoryExplanation,
    MemoryKind,
    RecallSignals,
    Status,
)

__version__ = "1.0.0a2"  # bench-driven production fixes (I1/I3/I4/I8/C2/C3/C4 + gate tuning)
__all__ = [
    "Answer",
    "Dream",
    "DreamError",
    "DreamErrorType",
    "DreamEvent",
    "DreamStats",
    "GateResult",
    "HealthReport",
    "MemGC",
    "Memory",
    "MemoryExplanation",
    "MemoryKind",
    "PromotionGates",
    "RecallSignals",
    "ScoreWeights",
    "Status",
]
