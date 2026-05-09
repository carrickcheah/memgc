"""Agent loops for memgc.

Currently exposes only PRISM (Precision-Recall Iterative Selection).
Future agents (ReAct, PAR-RAG) would live alongside ``prism.py`` and be
selected via the ``agent`` parameter on ``MemGC.answer()``.
"""

from .prism import PrismAgent

__all__ = ["PrismAgent"]
