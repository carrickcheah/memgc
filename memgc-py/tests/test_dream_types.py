"""Type contracts for the Dream return + supporting types."""

from __future__ import annotations

from pathlib import Path

from memgc.dream.types import (
    Dream,
    DreamError,
    DreamErrorType,
    DreamEvent,
    DreamStats,
    PromotionGates,
)


def test_dream_stats_default_zero() -> None:
    s = DreamStats()
    assert s.scanned == 0 and s.archived == 0
    assert s.kept == 0 and s.promoted == 0 and s.merged == 0
    assert s.elapsed_s == 0.0
    assert s.archived_ids == []
    assert s.merged_ids == []
    assert s.insight_ids == []
    assert s.decisions == {"KEEP": 0, "ARCHIVE": 0, "MERGE": 0, "PRUNE": 0}


def test_promotion_gates_default_values() -> None:
    g = PromotionGates()
    assert g.min_score == 0.15
    assert g.min_recall_count == 1
    assert g.min_unique_queries == 1


def test_promotion_gates_archive_iff_all_three_fail() -> None:
    g = PromotionGates()

    # All three fail → archive
    assert g.archives(score=0.05, recall_count=0, distinct_queries=0)
    # Any single gate passes → do not archive
    assert not g.archives(score=0.15, recall_count=0, distinct_queries=0)
    assert not g.archives(score=0.05, recall_count=2, distinct_queries=0)
    assert not g.archives(score=0.05, recall_count=0, distinct_queries=3)
    # Boundary: equal to threshold is "pass" (passes gate)
    assert not g.archives(score=0.15, recall_count=0, distinct_queries=0)


def test_dream_completed_str_includes_status() -> None:
    d = Dream(
        status="completed",
        output_path=Path("/tmp/out.db"),
        diary_path=Path("/tmp/out.diary.md"),
        instructions=None,
        stats=DreamStats(scanned=10, archived=3, kept=7),
        error=None,
        started_at="2026-05-16T00:00:00Z",
        ended_at="2026-05-16T00:00:01Z",
    )
    s = str(d)
    assert "completed" in s


def test_dream_failed_str_includes_error_phase() -> None:
    err = DreamError(type=DreamErrorType.TIMEOUT, message="boom", phase=4)
    d = Dream(
        status="failed",
        output_path=None,
        diary_path=None,
        instructions=None,
        stats=DreamStats(),
        error=err,
        started_at="2026-05-16T00:00:00Z",
        ended_at="2026-05-16T00:00:01Z",
    )
    s = str(d)
    assert "FAILED" in s
    assert "4" in s  # the phase number appears


def test_dream_error_type_enum_has_required_members() -> None:
    expected = {
        "TIMEOUT", "INTERNAL_ERROR", "STORE_TOO_LARGE", "SESSION_UNAVAILABLE",
        "LLM_FAILED", "OUTPUT_PATH_BLOCKED", "INPUT_PATH_UNAVAILABLE",
    }
    actual_names = {m.name for m in DreamErrorType}
    assert expected <= actual_names


def test_dream_event_carries_phase_and_summary() -> None:
    ev = DreamEvent(
        phase="light", sub_phase=2, summary="scored 1000", elapsed_s=0.04
    )
    assert ev.phase == "light"
    assert ev.sub_phase == 2
    assert ev.summary == "scored 1000"
    assert ev.elapsed_s == 0.04
