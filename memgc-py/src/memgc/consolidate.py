"""Compress a conversation transcript into a dense YAML AgentState.

The result is generated fresh on each call and is never persisted in the
memgc database. AgentState is for the *agent* to consume, not memgc to store.
"""

from __future__ import annotations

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
    """Return a YAML AgentState snapshot for the given transcript."""
    if not messages:
        return ""
    prompt = CONSOLIDATE_PROMPT.format(transcript=_format_transcript(messages))
    response = llm.chat([ChatMessage(role="user", content=prompt)])
    return response.content.strip()
