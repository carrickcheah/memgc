"""Dream Diary markdown emission tests."""

from __future__ import annotations

from pathlib import Path

from memgc.dream.diary import write_diary
from memgc.dream.types import DreamStats


def test_write_diary_creates_markdown_with_yaml_frontmatter(tmp_path: Path) -> None:
    out = tmp_path / "d.md"
    stats = DreamStats(
        scanned=100, archived=12, merged=3, promoted=20, kept=88, insights_pending=2,
        elapsed_s=8.5,
        decisions={"KEEP": 5, "ARCHIVE": 12, "MERGE": 3, "PRUNE": 0},
    )
    write_diary(
        diary_path=out,
        dream_id="drm_abc",
        source_db_path=Path("/tmp/src.db"),
        output_db_path=Path("/tmp/out.db"),
        instructions="Focus on dates",
        stats=stats,
        decision_summaries=[
            {"cluster_id": 0, "decision": "MERGE", "reason": "near dupes about color"},
            {"cluster_id": 1, "decision": "ARCHIVE", "reason": "stale 1y+ ago"},
        ],
        insight_summaries=[{"text": "Alice prefers afternoon meetings."}],
    )
    text = out.read_text()
    assert text.startswith("---")              # yaml frontmatter
    assert "dream_id: drm_abc" in text
    assert "scanned: 100" in text
    assert "## Summary" in text
    assert "MERGE" in text
    assert "afternoon meetings" in text


def test_write_diary_handles_empty_decisions(tmp_path: Path) -> None:
    out = tmp_path / "e.md"
    write_diary(
        diary_path=out,
        dream_id="drm_empty",
        source_db_path=Path("/tmp/s.db"),
        output_db_path=Path("/tmp/o.db"),
        instructions=None,
        stats=DreamStats(),
        decision_summaries=[],
        insight_summaries=[],
    )
    text = out.read_text()
    assert "drm_empty" in text
    assert "## Summary" in text


def test_write_diary_creates_parent_directories(tmp_path: Path) -> None:
    nested = tmp_path / "nested" / "deep" / "diary.md"
    write_diary(
        diary_path=nested,
        dream_id="drm_nested",
        source_db_path=Path("/tmp/s.db"),
        output_db_path=Path("/tmp/o.db"),
        instructions=None,
        stats=DreamStats(),
        decision_summaries=[],
        insight_summaries=[],
    )
    assert nested.exists()


def test_write_diary_includes_instructions_when_present(tmp_path: Path) -> None:
    out = tmp_path / "i.md"
    write_diary(
        diary_path=out,
        dream_id="drm_x",
        source_db_path=Path("/tmp/s.db"),
        output_db_path=Path("/tmp/o.db"),
        instructions="Focus on user's medical history.",
        stats=DreamStats(),
        decision_summaries=[],
        insight_summaries=[],
    )
    text = out.read_text()
    assert "medical history" in text


def test_write_diary_includes_decision_distribution(tmp_path: Path) -> None:
    out = tmp_path / "d.md"
    write_diary(
        diary_path=out,
        dream_id="drm_dist",
        source_db_path=Path("/tmp/s.db"),
        output_db_path=Path("/tmp/o.db"),
        instructions=None,
        stats=DreamStats(decisions={"KEEP": 7, "ARCHIVE": 12, "MERGE": 1, "PRUNE": 0}),
        decision_summaries=[],
        insight_summaries=[],
    )
    text = out.read_text()
    # Each decision count appears
    assert "KEEP" in text and "7" in text
    assert "ARCHIVE" in text and "12" in text
