"""Tests for the PRISM agent loop in MemGC.answer()."""

from __future__ import annotations

import json
from collections.abc import Generator
from pathlib import Path

import pytest

from memgc import MemGC
from memgc.schema import Memory

from .conftest import MockEmbedder, QueuedMockLlm


@pytest.fixture
def populated_mc(
    tmp_path: Path,
) -> Generator[tuple[MemGC, list[Memory]], None, None]:
    """A MemGC populated with three memories, lazy LLM (set per-test)."""
    embedder = MockEmbedder()
    instance = MemGC.open(
        tmp_path / "prism.db",
        embedder=embedder,  # type: ignore[arg-type]
    )
    memories = [
        Memory(
            text="Caroline goes hiking on weekends",
            speaker="Caroline",
            embedding=embedder.embed_one("Caroline goes hiking on weekends"),
        ),
        Memory(
            text="Caroline loves mountain trails",
            speaker="Caroline",
            embedding=embedder.embed_one("Caroline loves mountain trails"),
        ),
        Memory(
            text="Melanie prefers indoor gym workouts",
            speaker="Melanie",
            embedding=embedder.embed_one("Melanie prefers indoor gym workouts"),
        ),
    ]
    for m in memories:
        instance.storage.insert(m)
    try:
        yield instance, memories
    finally:
        instance.close()


def _prism_responses(
    sub_questions: list[dict[str, object]],
    selector_keep: list[str],
    adder_keep: list[str],
    final_answer: str,
    verifier_pass: bool = True,
) -> list[str]:
    """Build the 9 PRISM responses (analyzer + 3*(selector + adder) + generator + verifier).

    The verifier defaults to PASS so tests don't trigger the regenerate path.
    """
    analyzer = json.dumps({"sub_questions": sub_questions})
    selector = json.dumps({"keep": selector_keep})
    adder = json.dumps({"keep": adder_keep})
    verifier = json.dumps(
        {"verdict": "PASS"} if verifier_pass else {"verdict": "REGENERATE", "fix_hint": "x"}
    )
    return [analyzer] + [selector, adder] * 3 + [final_answer, verifier]


def test_prism_full_loop_9_calls(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    mc, mems = populated_mc
    m1, m2, m3 = mems
    sub_qs = [
        {"text": "What does Caroline do?", "speakers": ["Caroline"], "date_range": None},
        {"text": "What does Melanie do?", "speakers": ["Melanie"], "date_range": None},
    ]
    llm = QueuedMockLlm(
        _prism_responses(
            sub_questions=sub_qs,
            selector_keep=[m1.id, m3.id],
            adder_keep=[m1.id, m2.id, m3.id],
            final_answer="Both have hobbies they enjoy regularly.",
        )
    )
    mc._llm = llm  # type: ignore[assignment]

    answer = mc.answer("What do Caroline and Melanie have in common?")

    assert answer.text == "Both have hobbies they enjoy regularly."
    assert str(answer) == "Both have hobbies they enjoy regularly."
    assert answer.mode == "agentic"
    # 1 analyzer + 6 selector/adder + 1 generator + 1 verifier = 9
    assert len(llm.calls) == 9


def test_prism_empty_question_returns_not_answerable(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    mc, _ = populated_mc
    llm = QueuedMockLlm([])
    mc._llm = llm  # type: ignore[assignment]

    assert mc.answer("   ").text == "Not Answerable"
    assert llm.calls == []


def test_prism_empty_pool_returns_not_answerable(tmp_path: Path) -> None:
    embedder = MockEmbedder()
    instance = MemGC.open(
        tmp_path / "empty.db",
        embedder=embedder,  # type: ignore[arg-type]
    )
    llm = QueuedMockLlm([json.dumps({"sub_questions": []})])
    instance._llm = llm  # type: ignore[assignment]
    try:
        assert instance.answer("anything").text == "Not Answerable"
        assert len(llm.calls) == 1  # only analyzer was called
    finally:
        instance.close()


def test_prism_malformed_analyzer_json_falls_back(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    mc, mems = populated_mc
    m1, _, _ = mems
    keep_one = json.dumps({"keep": [m1.id]})
    pass_verdict = json.dumps({"verdict": "PASS"})
    llm = QueuedMockLlm(
        [
            "this is not json",  # analyzer
            keep_one, keep_one,
            keep_one, keep_one,
            keep_one, keep_one,
            "Final answer.",
            pass_verdict,
        ]
    )
    mc._llm = llm  # type: ignore[assignment]

    answer = mc.answer("anything")

    assert answer.text == "Final answer."
    assert len(llm.calls) == 9  # analyzer fallback still consumes 1 call


def test_prism_malformed_selector_keeps_previous(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    mc, mems = populated_mc
    m1, _, _ = mems
    sub_qs = [{"text": "Q1", "speakers": ["any"], "date_range": None}]
    keep_one = json.dumps({"keep": [m1.id]})
    pass_verdict = json.dumps({"verdict": "PASS"})
    llm = QueuedMockLlm(
        [
            json.dumps({"sub_questions": sub_qs}),
            "{ broken json",       # selector iter 1 → falls back to []
            keep_one,              # adder iter 1
            "{ also broken",       # selector iter 2 → falls back to [m1.id]
            keep_one,              # adder iter 2
            keep_one,              # selector iter 3
            keep_one,              # adder iter 3
            "The answer.",
            pass_verdict,
        ]
    )
    mc._llm = llm  # type: ignore[assignment]

    answer = mc.answer("test question")

    assert answer.text == "The answer."


def test_prism_invalid_ids_dropped(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    mc, mems = populated_mc
    m1, _, _ = mems
    sub_qs = [{"text": "Q1", "speakers": ["any"], "date_range": None}]
    keep_with_fake = json.dumps({"keep": [m1.id, "fake-id-1234"]})
    pass_verdict = json.dumps({"verdict": "PASS"})
    llm = QueuedMockLlm(
        [
            json.dumps({"sub_questions": sub_qs}),
            keep_with_fake, keep_with_fake,
            keep_with_fake, keep_with_fake,
            keep_with_fake, keep_with_fake,
            "Done.",
            pass_verdict,
        ]
    )
    mc._llm = llm  # type: ignore[assignment]

    assert mc.answer("test").text == "Done."
    assert len(llm.calls) == 9


def test_prism_explicit_agentic_mode(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    """Verify mode='agentic' forces full PRISM pipeline (9 calls)."""
    mc, mems = populated_mc
    m1, _, _ = mems
    sub_qs = [{"text": "Q1", "speakers": ["any"], "date_range": None}]
    keep_one = json.dumps({"keep": [m1.id]})
    pass_verdict = json.dumps({"verdict": "PASS"})
    llm = QueuedMockLlm(
        [
            json.dumps({"sub_questions": sub_qs}),
            keep_one, keep_one, keep_one, keep_one, keep_one, keep_one,
            "Done.",
            pass_verdict,
        ]
    )
    mc._llm = llm  # type: ignore[assignment]

    answer = mc.answer("test", mode="agentic")
    assert answer.text == "Done."
    assert answer.mode == "agentic"
