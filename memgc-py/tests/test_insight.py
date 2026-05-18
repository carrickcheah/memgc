"""Phase 5 Insight Mining tests — mock LLM."""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from typing import Any

from memgc.dream.insight import InsightSessionResult, mine_insights_from_session
from memgc.llm.base import ChatMessage, ChatResponse


@dataclass
class _MockLlm:
    """Returns the next canned JSON response per call."""

    responses: list[str]
    calls: list[list[ChatMessage]] = field(default_factory=list)

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Any = None,
    ) -> ChatResponse:
        self.calls.append(messages)
        text = self.responses.pop(0)
        return ChatResponse(content=text, input_tokens=100, output_tokens=30)


def _msgs() -> list[dict[str, str]]:
    return [
        {"speaker": "Alice", "date": "2026-01-15", "text": "Did you finish the report?"},
        {"speaker": "Bob",   "date": "2026-01-15", "text": "Yes, sent it Tuesday morning."},
    ]


def test_insight_returns_new_facts() -> None:
    llm = _MockLlm(
        responses=[
            json.dumps(
                {
                    "new_facts": [
                        {"text": "Bob sent the report on Tuesday morning.", "speaker": "Bob"}
                    ]
                }
            )
        ]
    )
    result = mine_insights_from_session(
        session_messages=_msgs(), existing_memories=[], instructions=None, llm=llm,
    )
    assert isinstance(result, InsightSessionResult)
    assert len(result.facts) == 1
    assert result.facts[0].text == "Bob sent the report on Tuesday morning."
    assert result.facts[0].speaker == "Bob"


def test_insight_empty_new_facts() -> None:
    llm = _MockLlm(responses=[json.dumps({"new_facts": []})])
    result = mine_insights_from_session(
        session_messages=_msgs(), existing_memories=[], instructions=None, llm=llm,
    )
    assert isinstance(result, InsightSessionResult)
    assert result.facts == []


def test_insight_malformed_returns_empty() -> None:
    """Malformed LLM JSON → empty result with non-zero tokens (call still happened)."""
    llm = _MockLlm(responses=["garbage"])
    result = mine_insights_from_session(
        session_messages=_msgs(), existing_memories=[], instructions=None, llm=llm,
    )
    assert isinstance(result, InsightSessionResult)
    assert result.facts == []
    # tokens were spent even though parsing failed
    assert result.tokens_in == 100
    assert result.tokens_out == 30


def test_insight_caps_at_five_facts() -> None:
    """LLM returning 10 facts is capped at 5 to enforce the prompt's 0-5 bound."""
    too_many = [{"text": f"fact {i}", "speaker": "X"} for i in range(10)]
    llm = _MockLlm(responses=[json.dumps({"new_facts": too_many})])
    result = mine_insights_from_session(
        session_messages=_msgs(), existing_memories=[], instructions=None, llm=llm,
    )
    assert len(result.facts) == 5


def test_insight_threads_instructions() -> None:
    llm = _MockLlm(responses=[json.dumps({"new_facts": []})])
    mine_insights_from_session(
        session_messages=_msgs(),
        existing_memories=[],
        instructions="Focus on deadlines and ownership.",
        llm=llm,
    )
    rendered = " ".join(msg.content for msg in llm.calls[0])
    assert "deadlines and ownership" in rendered


def test_insight_handles_markdown_wrapped_json() -> None:
    wrapped = "```json\n" + json.dumps({"new_facts": [{"text": "t", "speaker": "S"}]}) + "\n```"
    llm = _MockLlm(responses=[wrapped])
    result = mine_insights_from_session(
        session_messages=_msgs(), existing_memories=[], instructions=None, llm=llm,
    )
    assert len(result.facts) == 1


def test_insight_filters_empty_text() -> None:
    """Facts with empty text should be filtered out."""
    llm = _MockLlm(
        responses=[
            json.dumps(
                {
                    "new_facts": [
                        {"text": "valid fact", "speaker": "A"},
                        {"text": "", "speaker": "A"},
                        {"text": "  ", "speaker": "B"},
                    ]
                }
            )
        ]
    )
    result = mine_insights_from_session(
        session_messages=_msgs(), existing_memories=[], instructions=None, llm=llm,
    )
    assert len(result.facts) == 1
    assert result.facts[0].text == "valid fact"
