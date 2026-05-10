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
from .schema import Answer, Memory, Status

__version__ = "0.3.7"
__all__ = ["Answer", "MemGC", "Memory", "Status"]
