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

    answer = mc.answer("What do Caroline and Melanie have in common?", n_samples=1)

    assert answer.text == "Both have hobbies they enjoy regularly."
    assert str(answer) == "Both have hobbies they enjoy regularly."
    # 1 analyzer + 6 selector/adder + 1 generator + 1 verifier = 9
    assert len(llm.calls) == 9


def test_prism_empty_question_returns_not_answerable(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    mc, _ = populated_mc
    llm = QueuedMockLlm([])
    mc._llm = llm  # type: ignore[assignment]

    assert mc.answer("   ", n_samples=1).text == "Not Answerable"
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

    answer = mc.answer("anything", n_samples=1)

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

    answer = mc.answer("test question", n_samples=1)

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

    assert mc.answer("test", n_samples=1).text == "Done."
    assert len(llm.calls) == 9


def test_prism_full_pipeline_9_calls(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    """Verify answer() runs full PRISM pipeline (9 LLM calls)."""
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

    answer = mc.answer("test", n_samples=1)
    assert answer.text == "Done."


def test_snippet_truncates_long_text() -> None:
    from memgc.agent.prism import _snippet

    short = "short text"
    long = "x" * 200
    assert _snippet(short) == short
    assert _snippet(long).endswith("...")
    assert len(_snippet(long)) <= 83  # 80 chars + "..."


def test_parse_keep_and_probe_extracts_both_fields() -> None:
    from memgc.agent.prism import PrismAgent

    valid = {"a", "b", "c"}
    keep, probe, parse_failed = PrismAgent._parse_keep_and_probe(
        '{"keep": ["a", "b"], "probe": "Jon prior job"}',
        valid,
        fallback=[],
    )
    assert keep == ["a", "b"]
    assert probe == "Jon prior job"
    assert parse_failed is False


def test_parse_keep_and_probe_no_probe() -> None:
    from memgc.agent.prism import PrismAgent

    keep, probe, parse_failed = PrismAgent._parse_keep_and_probe(
        '{"keep": ["a"]}', {"a"}, fallback=[]
    )
    assert keep == ["a"]
    assert probe is None
    assert parse_failed is False


def test_parse_keep_and_probe_empty_probe_string_is_none() -> None:
    from memgc.agent.prism import PrismAgent

    keep, probe, parse_failed = PrismAgent._parse_keep_and_probe(
        '{"keep": ["a"], "probe": "   "}', {"a"}, fallback=[]
    )
    assert keep == ["a"]
    assert probe is None
    assert parse_failed is False


def test_parse_keep_and_probe_parse_failure_signals() -> None:
    from memgc.agent.prism import PrismAgent

    keep, probe, parse_failed = PrismAgent._parse_keep_and_probe(
        "not json at all", {"a"}, fallback=["a"]
    )
    assert keep == ["a"]
    assert probe is None
    assert parse_failed is True


def test_prism_probe_widens_pool_for_next_iteration(
    populated_mc: tuple[MemGC, list[Memory]],
) -> None:
    """When Adder emits a probe, the next iteration should see new candidates."""
    mc, mems = populated_mc
    m1, _m2, _m3 = mems

    sub_qs = [{"text": "Q1", "speakers": ["any"], "date_range": None}]
    keep_one = json.dumps({"keep": [m1.id]})
    # Adder iter 1 emits a probe; iters 2 and 3 don't.
    adder_with_probe = json.dumps({"keep": [m1.id], "probe": "Caroline trails"})
    adder_normal = json.dumps({"keep": [m1.id]})
    pass_verdict = json.dumps({"verdict": "PASS"})

    llm = QueuedMockLlm(
        [
            json.dumps({"sub_questions": sub_qs}),
            keep_one, adder_with_probe,
            keep_one, adder_normal,
            keep_one, adder_normal,
            "Done.",
            pass_verdict,
        ]
    )
    mc._llm = llm  # type: ignore[assignment]

    answer = mc.answer("test", n_samples=1)
    assert answer.text == "Done."
    # Probe path is exercised; LLM call count unchanged (probe is recall, not LLM).
    assert len(llm.calls) == 9


def test_format_pool_snippet_mode_truncates_body(tmp_path: Path) -> None:
    from memgc.agent.prism import PrismAgent

    long_text = (
        "this memory is intentionally written to be much longer than eighty "
        "characters so we can verify truncation"
    )
    mems = [Memory(text=long_text, speaker="Test", date="2026-01-01")]
    mc = MemGC.open(tmp_path / "fmt.db", embedder=MockEmbedder())  # type: ignore[arg-type]
    agent = PrismAgent(mc=mc)

    full = agent._format_pool(mems, snippet=False)
    snip = agent._format_pool(mems, snippet=True)

    assert long_text in full
    assert long_text not in snip
    assert "..." in snip
    mc.close()


