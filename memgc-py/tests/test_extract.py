"""Tests for extract() — LLM extracts atomic facts, dedups, embeds, inserts."""

from __future__ import annotations

from memgc import MemGC
from memgc.extract import _parse_facts, extract

from .conftest import MockLlm


def test_parse_facts_filters_malformed() -> None:
    raw = """garbage line no colon
Alice: clean fact
   Bob: another fact
:: empty speaker
Charlie:
Dana: final"""
    facts = _parse_facts(raw)
    assert facts == [
        ("Alice", "clean fact"),
        ("Bob", "another fact"),
        ("Dana", "final"),
    ]


def test_extract_inserts_new_facts(mc: MemGC) -> None:
    llm = MockLlm(
        "Caroline: likes hiking\nCaroline: enjoys mountain views\nMelanie: prefers indoor gym"
    )
    inserted = extract(
        messages=[{"speaker": "Caroline", "text": "I love hiking and mountain views."}],
        llm=llm,
        embedder=mc.embedder,
        storage=mc.storage,
    )
    assert len(inserted) == 3

    rows = mc.storage.list_active()
    assert len(rows) == 3
    assert {r.speaker for r in rows} == {"Caroline", "Melanie"}


def test_extract_dedups_by_hash(mc: MemGC) -> None:
    llm = MockLlm("Alice: same exact fact")

    first = extract(
        messages=[{"speaker": "Alice", "text": "say it"}],
        llm=llm,
        embedder=mc.embedder,
        storage=mc.storage,
    )
    assert len(first) == 1

    second = extract(
        messages=[{"speaker": "Alice", "text": "say it again"}],
        llm=llm,
        embedder=mc.embedder,
        storage=mc.storage,
    )
    assert second == []


def test_extract_attaches_session_date(mc: MemGC) -> None:
    llm = MockLlm("Alice: dated fact")

    extract(
        messages=[{"speaker": "Alice", "text": "x"}],
        llm=llm,
        embedder=mc.embedder,
        storage=mc.storage,
        session_date="2026-05-09",
    )
    rows = mc.storage.list_active()
    assert len(rows) == 1
    assert rows[0].date == "2026-05-09"


def test_extract_empty_messages(mc: MemGC) -> None:
    llm = MockLlm("Alice: fact")
    assert (
        extract(messages=[], llm=llm, embedder=mc.embedder, storage=mc.storage) == []
    )
    # LLM should not have been called for empty input.
    assert llm.calls == []


def test_extract_no_facts_parsed(mc: MemGC) -> None:
    llm = MockLlm("garbage with no parseable lines")
    inserted = extract(
        messages=[{"speaker": "X", "text": "y"}],
        llm=llm,
        embedder=mc.embedder,
        storage=mc.storage,
    )
    assert inserted == []
