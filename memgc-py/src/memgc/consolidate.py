"""Compress a conversation transcript into a dense YAML AgentState.

The result is generated fresh on each call and is never persisted in the
memgc database. AgentState is for the *agent* to consume, not memgc to store.
"""

from __future__ import annotations

import yaml

from .llm.base import ChatMessage, LlmClient

CONSOLIDATE_PROMPT = """Compress the conversation below into a YAML AgentState snapshot.
The YAML must be dense, factual, and capture:
  identity: who the speakers are (name, role, key context)
  goals: what they are trying to achieve
  recent_events: significant things that happened
  preferences: likes / dislikes / habits revealed
  plans: future actions discussed

Use lists. Be concise. Aim for under 200 tokens. Output only valid YAML, no
prose around it.

Conversation:
{transcript}

YAML AgentState:"""


def _format_transcript(messages: list[dict[str, str]]) -> str:
    return "\n".join(
        f"{m.get('speaker', 'Unknown')}: {m.get('text', '')}" for m in messages
    )


def consolidate(messages: list[dict[str, str]], llm: LlmClient) -> str:
    """Return a YAML AgentState snapshot for the given transcript.

    Raises:
        ValueError: if ``messages`` is empty, or the LLM returns malformed
            YAML. v0.3.7 P4: previously empty input silently returned ``""``
            and malformed YAML was returned to the caller without validation,
            both of which corrupt callers' downstream state.
    """
    if not messages:
        raise ValueError("consolidate() requires at least one message")
    prompt = CONSOLIDATE_PROMPT.format(transcript=_format_transcript(messages))
    response = llm.chat([ChatMessage(role="user", content=prompt)])
    raw = response.content.strip()
    try:
        yaml.safe_load(raw)
    except yaml.YAMLError as exc:
        raise ValueError(
            f"consolidate() got malformed YAML from LLM "
            f"(first 200 chars: {raw[:200]!r}): {exc}"
        ) from exc
    return raw
