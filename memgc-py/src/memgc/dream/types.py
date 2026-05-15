"""Dream return type + supporting types.

The v1.0 dreaming() API returns ``Dream``, which wraps:
- ``status``: completed | failed | canceled
- ``output_path``: Path to the materialized output DB (None on failure before Phase 0)
- ``diary_path``: Path to the narrative diary markdown
- ``stats``: ``DreamStats`` (the legacy v0.4.0 stats live here now)
- ``error``: ``DreamError`` (populated on status='failed', None otherwise)
- timestamps + instructions echo

``DreamStats`` carries the per-run quantitative summary; was a top-level
return in v0.4.x, now nested inside ``Dream``.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import StrEnum
from pathlib import Path
from typing import Literal


class DreamErrorType(StrEnum):
    TIMEOUT = "timeout"
    INTERNAL_ERROR = "internal_error"
    STORE_TOO_LARGE = "store_too_large"
    SESSION_UNAVAILABLE = "session_unavailable"
    LLM_FAILED = "llm_failed"
    OUTPUT_PATH_BLOCKED = "output_path_blocked"
    INPUT_PATH_UNAVAILABLE = "input_path_unavailable"


@dataclass(frozen=True)
class DreamError:
    type: DreamErrorType
    message: str
    phase: int
    detail: dict[str, object] = field(default_factory=dict)


@dataclass(frozen=True)
class PromotionGates:
    """Multi-gate promotion criteria. Memory archived iff ALL three gates fail.

    Default thresholds bias toward conservative archiving — any recall or any
    distinct query protects a memory from archive. Bench tunes final defaults.
    """

    min_score: float = 0.10
    min_recall_count: int = 1
    min_unique_queries: int = 1

    def archives(self, score: float, recall_count: int, distinct_queries: int) -> bool:
        """Return True iff the memory should be archived (all three gates fail).

        A gate "fails" when the actual value is strictly less than the threshold.
        Equality with the threshold means the gate passes (= protective).
        """
        return (
            score < self.min_score
            and recall_count < self.min_recall_count
            and distinct_queries < self.min_unique_queries
        )


@dataclass(frozen=True)
class DreamStats:
    scanned: int = 0
    archived: int = 0
    merged: int = 0
    promoted: int = 0
    kept: int = 0
    insights_pending: int = 0
    elapsed_s: float = 0.0
    elapsed_per_phase: dict[str, float] = field(default_factory=dict)
    llm_calls: int = 0
    llm_tokens_in: int = 0
    llm_tokens_out: int = 0
    decisions: dict[str, int] = field(
        default_factory=lambda: {"KEEP": 0, "ARCHIVE": 0, "MERGE": 0, "PRUNE": 0}
    )
    archived_ids: list[str] = field(default_factory=list)
    merged_ids: list[str] = field(default_factory=list)
    insight_ids: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class Dream:
    """Return value of mc.dreaming()."""

    status: Literal["completed", "failed", "canceled"]
    output_path: Path | None
    diary_path: Path | None
    instructions: str | None
    stats: DreamStats
    error: DreamError | None
    started_at: str
    ended_at: str

    def __str__(self) -> str:
        if self.status == "failed":
            assert self.error is not None
            return f"Dream FAILED in phase {self.error.phase}: {self.error.message}"
        return (
            f"Dream {self.status}: scanned={self.stats.scanned}"
            f" archived={self.stats.archived} elapsed={self.stats.elapsed_s:.2f}s"
        )


@dataclass(frozen=True)
class DreamEvent:
    """One event in the dreaming pipeline; emitted via on_event callback."""

    phase: Literal["light", "rem", "deep"]
    sub_phase: int
    summary: str
    elapsed_s: float
    detail: dict[str, object] = field(default_factory=dict)
