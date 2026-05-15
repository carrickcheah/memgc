"""Phase 4 — LLM Judge per cluster.

One LLM call per cluster, output strict JSON, validated. Failures
default to KEEP (fail-safe: no data loss on bad model output).
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from enum import StrEnum
from pathlib import Path

from ..llm.base import ChatMessage, LlmClient
from ..schema import Memory


class JudgeDecision(StrEnum):
    KEEP = "KEEP"
    ARCHIVE = "ARCHIVE"
    MERGE = "MERGE"
    PRUNE = "PRUNE"


@dataclass(frozen=True)
class JudgeOutcome:
    decision: JudgeDecision
    reason: str
    archive_ids: list[str] = field(default_factory=list)
    survive_ids: list[str] = field(default_factory=list)
    canonical_memory: str | None = None
    tokens_in: int = 0
    tokens_out: int = 0


_PROMPT_PATH = Path(__file__).parent.parent / "prompts" / "judge.md"


def _load_prompt_template() -> str:
    return _PROMPT_PATH.read_text(encoding="utf-8")


def _render_cluster_memories(memories: list[Memory]) -> str:
    lines = []
    for m in memories:
        prefix = f"[id={m.id} v={m.version} rc={m.recall_count}]"
        speaker = f"({m.speaker}, {m.date})" if m.speaker else ""
        lines.append(f"  {prefix} {speaker} {m.text}")
    return "\n".join(lines)


def _render_linked_quotes(quotes: list[dict[str, str]]) -> str:
    if not quotes:
        return "(no linked session quotes available)"
    return "\n".join(
        f"  {q.get('speaker', '?')} ({q.get('date', '?')}): {q.get('text', '')}"
        for q in quotes
    )


def _parse_decision(text: str, cluster_ids: list[str]) -> JudgeOutcome | None:
    """Strict JSON parse + validation. Returns None on malformed."""
    s = text.strip()
    # Some models wrap JSON in ```json ... ``` fences; strip them
    if s.startswith("```"):
        s = s.strip("`")
        if s.lower().startswith("json"):
            s = s[4:]
        s = s.strip()
    try:
        obj = json.loads(s)
        dec = JudgeDecision(obj["decision"])
        reason = str(obj.get("reason", "")).strip()
    except (json.JSONDecodeError, ValueError, KeyError):
        return None

    cluster_set = set(cluster_ids)
    if dec is JudgeDecision.KEEP:
        return JudgeOutcome(decision=dec, reason=reason)
    if dec is JudgeDecision.ARCHIVE:
        return JudgeOutcome(decision=dec, reason=reason, archive_ids=list(cluster_ids))
    if dec is JudgeDecision.MERGE:
        canon = str(obj.get("canonical_memory", "")).strip()
        if not canon:
            return None
        return JudgeOutcome(
            decision=dec,
            reason=reason,
            archive_ids=list(cluster_ids),
            canonical_memory=canon,
        )
    if dec is JudgeDecision.PRUNE:
        survive = obj.get("survive_ids", [])
        archive = obj.get("archive_ids", [])
        if not isinstance(survive, list) or not isinstance(archive, list):
            return None
        s_set, a_set = set(survive), set(archive)
        if s_set | a_set != cluster_set:
            return None
        return JudgeOutcome(
            decision=dec,
            reason=reason,
            archive_ids=list(a_set),
            survive_ids=list(s_set),
        )
    return None


def judge_cluster(
    cluster_memories: list[Memory],
    linked_quotes: list[dict[str, str]],
    instructions: str | None,
    llm: LlmClient,
    *,
    temperature: float = 0.0,
) -> JudgeOutcome:
    """Run one Judge LLM call on a cluster. Returns parsed outcome.

    Fail-safe: on malformed JSON OR validation failure, retries ONCE.
    If still malformed, returns KEEP outcome with reason 'judge: malformed
    response after retry' — never archives on parser failure.
    """
    template = _load_prompt_template()
    user_prompt = (
        template.replace("{instructions}", instructions or "(none provided)")
        .replace("{cluster_memories}", _render_cluster_memories(cluster_memories))
        .replace("{linked_quotes}", _render_linked_quotes(linked_quotes))
    )
    cluster_ids = [m.id for m in cluster_memories]

    messages: list[ChatMessage] = [
        ChatMessage(role="system", content="You output strict JSON only. No prose."),
        ChatMessage(role="user", content=user_prompt),
    ]
    tokens_in = 0
    tokens_out = 0

    for _attempt in range(2):
        try:
            resp = llm.chat(
                messages,
                response_format={"type": "json_object"},
                temperature=temperature,
            )
            text = resp.content
            tokens_in += resp.input_tokens
            tokens_out += resp.output_tokens
            outcome = _parse_decision(text or "", cluster_ids)
            if outcome is not None:
                return JudgeOutcome(
                    decision=outcome.decision,
                    reason=outcome.reason,
                    archive_ids=outcome.archive_ids,
                    survive_ids=outcome.survive_ids,
                    canonical_memory=outcome.canonical_memory,
                    tokens_in=tokens_in,
                    tokens_out=tokens_out,
                )
            # Malformed — nudge for retry
            messages = [
                *messages,
                ChatMessage(role="assistant", content=text or ""),
                ChatMessage(
                    role="user",
                    content=(
                        "Your previous response was not valid JSON or did not "
                        "match the schema. Output JSON only with the required "
                        "fields. Try again."
                    ),
                ),
            ]
        except Exception:
            break

    return JudgeOutcome(
        decision=JudgeDecision.KEEP,
        reason="judge: malformed response after retry",
        tokens_in=tokens_in,
        tokens_out=tokens_out,
    )
