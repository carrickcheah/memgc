"""I1 regression: insight mining token usage must be counted once per call, not Nx facts."""

from __future__ import annotations

import json
from dataclasses import dataclass

from memgc.dream.insight import InsightSessionResult, mine_insights_from_session
from memgc.llm.base import ChatResponse


@dataclass
class _Llm3Facts:
    def chat(self, messages, *, response_format=None, temperature=0.0):
        return ChatResponse(
            content=json.dumps({
                "new_facts": [
                    {"text": "fact A", "speaker": "X"},
                    {"text": "fact B", "speaker": "X"},
                    {"text": "fact C", "speaker": "X"},
                ]
            }),
            input_tokens=300,
            output_tokens=60,
        )


def test_insight_tokens_counted_once_per_call() -> None:
    """A single LLM call returning 3 facts should count tokens ONCE, not 3x."""
    result = mine_insights_from_session(
        session_messages=[{"speaker": "X", "date": "2026-01-01", "text": "hello"}],
        existing_memories=[],
        instructions=None,
        llm=_Llm3Facts(),
    )
    assert isinstance(result, InsightSessionResult)
    assert len(result.facts) == 3
    assert result.tokens_in == 300, f"expected 300, got {result.tokens_in}"
    assert result.tokens_out == 60, f"expected 60, got {result.tokens_out}"


def test_insight_zero_facts_still_returns_call_tokens() -> None:
    """Even when the LLM returns 0 facts, tokens spent are reported."""
    @dataclass
    class _EmptyLlm:
        def chat(self, messages, *, response_format=None, temperature=0.0):
            return ChatResponse(
                content=json.dumps({"new_facts": []}),
                input_tokens=200, output_tokens=5,
            )

    result = mine_insights_from_session(
        session_messages=[{"speaker": "X", "date": "2026-01-01", "text": "hi"}],
        existing_memories=[],
        instructions=None,
        llm=_EmptyLlm(),
    )
    assert isinstance(result, InsightSessionResult)
    assert result.facts == []
    assert result.tokens_in == 200
    assert result.tokens_out == 5
