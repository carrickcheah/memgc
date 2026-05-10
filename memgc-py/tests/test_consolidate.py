"""Tests for consolidate() — LLM compresses transcript to YAML AgentState."""

from __future__ import annotations

import pytest

from memgc.consolidate import consolidate

from .conftest import MockLlm


def test_consolidate_returns_yaml_content() -> None:
    yaml_doc = "identity:\n  speaker: Caroline\ngoals:\n  - finish hike"
    llm = MockLlm(yaml_doc)
    result = consolidate([{"speaker": "Caroline", "text": "I'm hiking"}], llm)
    assert "identity" in result
    assert "Caroline" in result


def test_consolidate_strips_surrounding_whitespace() -> None:
    llm = MockLlm("\n\n  yaml content here  \n\n")
    result = consolidate([{"speaker": "X", "text": "y"}], llm)
    assert result == "yaml content here"


def test_consolidate_empty_raises() -> None:
    llm = MockLlm("never called")
    with pytest.raises(ValueError, match="at least one message"):
        consolidate([], llm)
    assert llm.calls == []


def test_consolidate_malformed_yaml_raises() -> None:
    # Unclosed block + unbalanced quotes => yaml.YAMLError.
    llm = MockLlm("identity:\n  - 'unclosed")
    with pytest.raises(ValueError, match="malformed YAML"):
        consolidate([{"speaker": "X", "text": "y"}], llm)


def test_consolidate_passes_transcript_to_llm() -> None:
    llm = MockLlm("identity: X")
    consolidate(
        [{"speaker": "Alice", "text": "hello"}, {"speaker": "Bob", "text": "world"}],
        llm,
    )
    assert len(llm.calls) == 1
    prompt = llm.calls[0][0][0].content
    assert "Alice: hello" in prompt
    assert "Bob: world" in prompt
