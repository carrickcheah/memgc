"""mc.explain(selector) — per-memory score + gate breakdown.

Selector matches in order:
  1. exact memory_id (UUID-shaped) → exactly one row
  2. text substring → first match (warns via .ambiguous if multiple)
  3. entity name (case-insensitive) → memories tagged with that entity
"""

from __future__ import annotations

import re
from datetime import UTC, datetime
from typing import TYPE_CHECKING

from .dream.score import (
    DEFAULT_HALF_LIFE_DAYS,
    DEFAULT_WEIGHTS,
    score_components,
    weighted_score,
)
from .dream.types import PromotionGates
from .schema import GateResult, Memory, MemoryExplanation, RecallSignals

if TYPE_CHECKING:
    from .memgc import MemGC


_UUID_RE = re.compile(
    r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
    re.IGNORECASE,
)


def _is_uuid(s: str) -> bool:
    return bool(_UUID_RE.match(s))


def _find_matches(mc: MemGC, selector: str) -> list[Memory]:
    """Try UUID → substring → entity. Returns matches list (may be empty)."""
    storage = mc.storage
    if _is_uuid(selector):
        mem = storage.get_by_id(selector)
        return [mem] if mem is not None else []

    # Substring on text (active memories only)
    rows = storage.conn.execute(
        "SELECT * FROM memory WHERE status = 'active' AND text LIKE ?",
        (f"%{selector}%",),
    ).fetchall()
    if rows:
        return [storage._row_to_memory(r) for r in rows]

    # Entity name (case-insensitive)
    rows = storage.conn.execute(
        "SELECT m.* FROM memory m "
        "JOIN memory_entity me ON me.memory_id = m.id "
        "JOIN entity e ON e.id = me.entity_id "
        "WHERE m.status = 'active' AND LOWER(e.name) = LOWER(?)",
        (selector,),
    ).fetchall()
    return [storage._row_to_memory(r) for r in rows]


def explain(mc: MemGC, selector: str) -> MemoryExplanation:
    """Match the selector, score it, and return a MemoryExplanation."""
    matches = _find_matches(mc, selector)
    if not matches:
        placeholder = Memory(text=f"(no match for selector: {selector})", embedding=[0.0])
        return MemoryExplanation(
            memory=placeholder,
            score_components={
                k: 0.0
                for k in (
                    "frequency",
                    "relevance",
                    "recency",
                    "diversity",
                    "consolidation",
                    "conceptual",
                )
            },
            weighted_score=0.0,
            gates={},
            would_archive=False,
            related=[],
            ambiguous=False,
        )

    primary, others = matches[0], matches[1:]
    entity_count = mc.storage.entity_counts_for([primary.id]).get(primary.id, 0)
    signals = mc.storage.recall_signals_for([primary.id]).get(
        primary.id, RecallSignals(0.0, 0, 0)
    )
    now = datetime.now(UTC)
    components = score_components(
        primary, now, DEFAULT_HALF_LIFE_DAYS, entity_count, signals,
    )
    score = weighted_score(
        primary, now, DEFAULT_HALF_LIFE_DAYS, DEFAULT_WEIGHTS,
        entity_count, signals,
    )
    gates = PromotionGates()
    # I2 — recall_count gate must use the same signal the orchestrator feeds
    # ``PromotionGates.archives()``: ``RecallSignals.total_hits`` (COUNT(*) from
    # ``memory_recall_log``), NOT the denormalized ``Memory.recall_count`` column.
    # The two can diverge, so using the column here made ``would_archive`` predict
    # a decision the dream pipeline would not actually take.
    recall_hits = signals.total_hits
    gate_results: dict[str, GateResult] = {
        "min_score": GateResult(
            name="min_score",
            threshold=gates.min_score,
            actual=score,
            passes=score >= gates.min_score,
        ),
        "min_recall_count": GateResult(
            name="min_recall_count",
            threshold=gates.min_recall_count,
            actual=recall_hits,
            passes=recall_hits >= gates.min_recall_count,
        ),
        "min_unique_queries": GateResult(
            name="min_unique_queries",
            threshold=gates.min_unique_queries,
            actual=signals.distinct_queries,
            passes=signals.distinct_queries >= gates.min_unique_queries,
        ),
    }
    would_archive = gates.archives(score, recall_hits, signals.distinct_queries)

    return MemoryExplanation(
        memory=primary,
        score_components=components,
        weighted_score=score,
        gates=gate_results,
        would_archive=would_archive,
        related=others,
        ambiguous=len(others) > 0 and not _is_uuid(selector),
    )
