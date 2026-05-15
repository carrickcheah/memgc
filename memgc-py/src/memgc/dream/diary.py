"""Markdown Dream Diary — operator-friendly narrative artifact.

Emitted alongside the output DB on every dreaming() call. Markdown
body with YAML frontmatter (machine-parseable header, human-readable body).
"""

from __future__ import annotations

from datetime import UTC, datetime
from pathlib import Path

from .types import DreamStats


def write_diary(
    diary_path: Path,
    dream_id: str,
    source_db_path: Path,
    output_db_path: Path,
    instructions: str | None,
    stats: DreamStats,
    decision_summaries: list[dict[str, object]],
    insight_summaries: list[dict[str, object]],
) -> None:
    """Write a narrative diary entry to ``diary_path``.

    The file is markdown with a YAML frontmatter block carrying the structured
    metadata. The body summarizes the run for human operators.
    """
    diary_path.parent.mkdir(parents=True, exist_ok=True)
    now_iso = datetime.now(UTC).isoformat()

    frontmatter = "\n".join(
        [
            "---",
            f"dream_id: {dream_id}",
            f"source_db: {source_db_path}",
            f"output_db: {output_db_path}",
            f"timestamp: {now_iso}",
            f"scanned: {stats.scanned}",
            f"archived: {stats.archived}",
            f"merged: {stats.merged}",
            f"promoted: {stats.promoted}",
            f"insights_pending: {stats.insights_pending}",
            f"elapsed_s: {stats.elapsed_s:.3f}",
            f"llm_calls: {stats.llm_calls}",
            "---",
        ]
    )

    body_parts: list[str] = []
    body_parts.append(f"# Dream Diary — {now_iso}\n")
    body_parts.append(f"**Dream id:** `{dream_id}`  ")
    body_parts.append(f"**Source:** `{source_db_path}`  ")
    body_parts.append(f"**Output:** `{output_db_path}`")
    if instructions:
        body_parts.append(f"\n**Instructions:** {instructions}\n")

    body_parts.append("\n## Summary\n")
    body_parts.append(f"- Scanned: {stats.scanned}")
    body_parts.append(f"- Archived: {stats.archived}")
    body_parts.append(f"- Merged: {stats.merged}")
    body_parts.append(f"- Promoted: {stats.promoted}")
    body_parts.append(f"- New insights pending: {stats.insights_pending}")
    body_parts.append(f"- Elapsed: {stats.elapsed_s:.2f}s")
    body_parts.append(
        f"- LLM calls: {stats.llm_calls} "
        f"(tokens in={stats.llm_tokens_in}, out={stats.llm_tokens_out})\n"
    )

    if stats.decisions:
        body_parts.append("\n### Decision distribution\n")
        for k, v in stats.decisions.items():
            body_parts.append(f"- {k}: {v}")

    if decision_summaries:
        body_parts.append("\n## Cluster decisions\n")
        for d in decision_summaries:
            cid = d.get("cluster_id", "?")
            dec = d.get("decision", "?")
            reason = d.get("reason", "")
            body_parts.append(f"- **Cluster {cid}** — {dec}: {reason}")

    if insight_summaries:
        body_parts.append("\n## Insights surfaced (pending Deep promotion)\n")
        for i, ins in enumerate(insight_summaries, start=1):
            text = ins.get("text", "")
            body_parts.append(f"{i}. {text}")

    body_parts.append("\n---\n")
    body_parts.append(
        "_Insights live in the output DB as `kind='insight'` and "
        "`status='active'`. They are NOT recallable until a future "
        "`dreaming()` Deep phase scores and promotes them._\n"
    )

    diary_path.write_text(
        frontmatter + "\n\n" + "\n".join(body_parts), encoding="utf-8"
    )
