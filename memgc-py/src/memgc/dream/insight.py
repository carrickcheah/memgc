"""Phase 5 — Insight Mining from session transcripts.

One LLM call per session, output JSON, parsed into InsightFact objects.
On any parse failure or LLM exception, returns empty list (no data loss).
Insights are stored with kind='insight', status='active' but NOT recallable
until promoted by a future Deep phase (anti-hallucination guardrail).
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

from ..llm.base import ChatMessage, LlmClient
from ..schema import Memory

_PROMPT_PATH = Path(__file__).parent.parent / "prompts" / "insight.md"

_MAX_FACTS = 5


@dataclass(frozen=True)
class InsightFact:
    text: str
    speaker: str | None


@dataclass(frozen=True)
class InsightSessionResult:
    """One LLM call's output: facts + call-level token counts (counted once, not Nx)."""

    facts: list[InsightFact]
    tokens_in: int
    tokens_out: int


def _load_prompt_template() -> str:
    return _PROMPT_PATH.read_text(encoding="utf-8")


def _render_transcript(messages: list[dict[str, str]]) -> str:
    lines = []
    for m in messages:
        speaker = m.get("speaker", "?")
        date = m.get("date", "")
        text = m.get("text", "")
        date_part = f" ({date})" if date else ""
        lines.append(f"  {speaker}{date_part}: {text}")
    return "\n".join(lines)


def _render_existing(memories: list[Memory]) -> str:
    if not memories:
        return "(no existing memories)"
    lines = []
    for m in memories:
        speaker_part = f" ({m.speaker})" if m.speaker else ""
        lines.append(f"  [{m.id[:8]}]{speaker_part} {m.text}")
    return "\n".join(lines)


def _parse_facts(text: str) -> list[dict[str, str]] | None:
    """Parse JSON response, stripping markdown fences if present. Returns None on failure."""
    s = text.strip()
    if s.startswith("```"):
        s = s.strip("`")
        if s.lower().startswith("json"):
            s = s[4:]
        s = s.strip()
    try:
        obj = json.loads(s)
        facts = obj.get("new_facts", [])
        if not isinstance(facts, list):
            return None
        return facts
    except (json.JSONDecodeError, ValueError, KeyError):
        return None


def mine_insights_from_session(
    session_messages: list[dict[str, str]],
    existing_memories: list[Memory],
    instructions: str | None,
    llm: LlmClient,
    *,
    temperature: float = 0.0,
) -> InsightSessionResult:
    """Mine up to 5 new atomic facts from a session transcript.

    Args:
        session_messages: The full session transcript as a list of message dicts
                          with keys 'speaker', 'date', 'text'.
        existing_memories: Active memories already derived from this session.
        instructions:      Optional operator instructions threaded into the prompt.
        llm:               Any object satisfying the LlmClient protocol.
        temperature:       LLM sampling temperature (default 0.0 for determinism).

    Returns:
        InsightSessionResult with up to 5 InsightFact objects and call-level token
        counts (tokens are counted once per call, not once per fact).
        On parse failure or LLM error, returns an empty result with zero tokens.
    """
    template = _load_prompt_template()
    user_prompt = (
        template
        .replace("{instructions}", instructions or "(none provided)")
        .replace("{transcript}", _render_transcript(session_messages))
        .replace("{existing_memories}", _render_existing(existing_memories))
    )

    messages: list[ChatMessage] = [
        ChatMessage(role="system", content="You output strict JSON only. No prose."),
        ChatMessage(role="user", content=user_prompt),
    ]

    try:
        resp = llm.chat(
            messages,
            response_format={"type": "json_object"},
            temperature=temperature,
        )
        tokens_in = resp.input_tokens
        tokens_out = resp.output_tokens
        raw_facts = _parse_facts(resp.content or "")
        if raw_facts is None:
            return InsightSessionResult(facts=[], tokens_in=tokens_in, tokens_out=tokens_out)

        results: list[InsightFact] = []
        for item in raw_facts[:_MAX_FACTS]:
            text = str(item.get("text", "")).strip()
            if not text:
                continue
            speaker_raw = item.get("speaker")
            speaker = str(speaker_raw).strip() if speaker_raw is not None else None
            results.append(InsightFact(text=text, speaker=speaker or None))
        return InsightSessionResult(facts=results, tokens_in=tokens_in, tokens_out=tokens_out)

    except Exception:
        return InsightSessionResult(facts=[], tokens_in=0, tokens_out=0)
