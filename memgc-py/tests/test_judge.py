"""Phase 4 LLM Judge tests — uses a mock LLM."""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from typing import Any

from memgc.dream.judge import JudgeDecision, judge_cluster
from memgc.llm.base import ChatMessage, ChatResponse
from memgc.schema import Memory


@dataclass
class _MockLlm:
    """Returns the next canned response per call, using the LlmClient protocol."""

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


def _mems(n: int) -> list[Memory]:
    return [Memory(text=f"fact {i}", embedding=[0.0] * 1024) for i in range(n)]


def test_judge_parses_keep_decision() -> None:
    llm = _MockLlm(
        responses=[json.dumps({"decision": "KEEP", "reason": "all distinct"})]
    )
    outcome = judge_cluster(
        cluster_memories=_mems(2),
        linked_quotes=[],
        instructions=None,
        llm=llm,
    )
    assert outcome.decision == JudgeDecision.KEEP
    assert outcome.reason == "all distinct"
    assert outcome.canonical_memory is None
    assert outcome.archive_ids == []


def test_judge_parses_archive_decision_marks_all_for_archive() -> None:
    mems = _mems(3)
    llm = _MockLlm(
        responses=[json.dumps({"decision": "ARCHIVE", "reason": "stale"})]
    )
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.decision == JudgeDecision.ARCHIVE
    assert set(outcome.archive_ids) == {m.id for m in mems}


def test_judge_parses_merge_decision_extracts_canonical() -> None:
    mems = _mems(3)
    canonical = "Speaker likes blue."
    llm = _MockLlm(
        responses=[
            json.dumps(
                {
                    "decision": "MERGE",
                    "reason": "near dupes",
                    "canonical_memory": canonical,
                }
            )
        ]
    )
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.decision == JudgeDecision.MERGE
    assert outcome.canonical_memory == canonical
    assert set(outcome.archive_ids) == {m.id for m in mems}


def test_judge_parses_prune_decision_validates_partition() -> None:
    mems = _mems(4)
    survive = [mems[0].id, mems[1].id]
    archive = [mems[2].id, mems[3].id]
    llm = _MockLlm(
        responses=[
            json.dumps(
                {
                    "decision": "PRUNE",
                    "reason": "two stale",
                    "survive_ids": survive,
                    "archive_ids": archive,
                }
            )
        ]
    )
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.decision == JudgeDecision.PRUNE
    assert set(outcome.archive_ids) == set(archive)
    assert set(outcome.survive_ids) == set(survive)


def test_judge_prune_rejected_when_partition_does_not_cover_cluster() -> None:
    """A PRUNE whose survive+archive doesn't equal the cluster falls back to KEEP."""
    mems = _mems(3)
    llm = _MockLlm(
        responses=[
            json.dumps(
                {
                    "decision": "PRUNE",
                    "reason": "broken partition",
                    "survive_ids": [mems[0].id],
                    "archive_ids": [mems[1].id],  # missing mems[2]
                }
            ),
            json.dumps({"decision": "KEEP", "reason": "retry recovered"}),
        ]
    )
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    # First response failed partition validation → retry → second succeeds
    assert outcome.decision == JudgeDecision.KEEP


def test_judge_merge_rejected_when_canonical_missing() -> None:
    """MERGE without canonical_memory falls back via retry."""
    mems = _mems(2)
    llm = _MockLlm(
        responses=[
            json.dumps({"decision": "MERGE", "reason": "near dupes"}),  # no canonical
            json.dumps({"decision": "KEEP", "reason": "retry"}),
        ]
    )
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.decision == JudgeDecision.KEEP


def test_judge_falls_back_to_keep_on_two_malformed_responses() -> None:
    """Both attempts fail → default KEEP (no data loss)."""
    mems = _mems(2)
    llm = _MockLlm(responses=["garbage", "still garbage"])
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.decision == JudgeDecision.KEEP
    assert "malformed" in outcome.reason.lower()


def test_judge_threads_instructions_into_prompt() -> None:
    mems = _mems(2)
    llm = _MockLlm(
        responses=[json.dumps({"decision": "KEEP", "reason": "ok"})]
    )
    judge_cluster(
        cluster_memories=mems,
        linked_quotes=[],
        instructions="Focus on coding-style facts.",
        llm=llm,
    )
    # Check that the instruction appeared in the user message content
    rendered = " ".join(msg.content for msg in llm.calls[0])
    assert "Focus on coding-style facts" in rendered


def test_judge_captures_token_usage() -> None:
    mems = _mems(2)
    llm = _MockLlm(
        responses=[json.dumps({"decision": "KEEP", "reason": "ok"})]
    )
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.tokens_in == 100
    assert outcome.tokens_out == 30


def test_judge_handles_markdown_wrapped_json() -> None:
    """Some LLMs wrap output in ```json blocks; parser should strip them."""
    mems = _mems(2)
    wrapped = "```json\n" + json.dumps({"decision": "KEEP", "reason": "ok"}) + "\n```"
    llm = _MockLlm(responses=[wrapped])
    outcome = judge_cluster(
        cluster_memories=mems, linked_quotes=[], instructions=None, llm=llm,
    )
    assert outcome.decision == JudgeDecision.KEEP
