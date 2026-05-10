"""Decay-based GC pass.

Score every active memory and archive those whose score has fallen below
a threshold. No LLM calls, no embeddings — pure DB read + write.

Score formula:
    score = (recall_count + 1) * exp(-age_days / half_life_days)

where ``age_days`` is the time since ``last_recalled_at`` (or
``created_at`` if the row was never recalled).

Default half-life of 90 days means an untouched, never-recalled memory
falls below the default 0.1 threshold around ~210 days old.
"""

from __future__ import annotations

import math
from datetime import UTC, datetime

from .schema import Memory
from .storage import Storage

DEFAULT_HALF_LIFE_DAYS = 90.0
DEFAULT_THRESHOLD = 0.1


def _score(memory: Memory, now: datetime, half_life_days: float) -> float:
    last_iso = memory.last_recalled_at or memory.created_at
    last = datetime.fromisoformat(last_iso)
    # v0.3.7 P3: timestamps from legacy DBs may be timezone-naive. Subtracting
    # a naive datetime from `now` (which is always UTC-aware) raises
    # TypeError, crashing every sweep() call on those rows. Promote naive
    # to UTC before the diff. New rows always store UTC-aware ISO via
    # ``datetime.now(UTC).isoformat()`` so this only touches legacy data.
    if last.tzinfo is None:
        last = last.replace(tzinfo=UTC)
    age_days = (now - last).total_seconds() / 86400.0
    decay = math.exp(-age_days / half_life_days)
    return (memory.recall_count + 1) * decay


def sweep(
    storage: Storage,
    threshold: float = DEFAULT_THRESHOLD,
    half_life_days: float = DEFAULT_HALF_LIFE_DAYS,
) -> int:
    """Archive active memories whose decay score is below ``threshold``."""
    now = datetime.now(UTC)
    archived = 0
    for memory in storage.list_active():
        if _score(memory, now, half_life_days) < threshold:
            storage.archive(memory.id)
            archived += 1
    return archived
