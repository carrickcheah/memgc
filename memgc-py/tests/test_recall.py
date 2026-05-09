"""Tests for MemGC.recall() — one-shot hybrid retrieve."""

from __future__ import annotations

from memgc import MemGC
from memgc.schema import Memory


def test_recall_empty_store_returns_empty(mc: MemGC) -> None:
    assert mc._recall("anything") == []


def test_recall_empty_query_returns_empty(mc: MemGC) -> None:
    emb = mc.embedder.embed_one("anything")
    mc.storage.insert(Memory(text="something stored", embedding=emb))
    assert mc._recall("") == []


def test_recall_returns_memory_objects(mc: MemGC) -> None:
    text = "Caroline likes hiking"
    emb = mc.embedder.embed_one(text)
    mc.storage.insert(Memory(text=text, speaker="Caroline", embedding=emb))

    result = mc._recall("hiking")
    assert len(result) == 1
    assert isinstance(result[0], Memory)
    assert result[0].text == text
    assert result[0].speaker == "Caroline"


def test_recall_ranks_keyword_match_first(mc: MemGC) -> None:
    for text in ["apple banana cherry", "dog elephant fox", "carrot date eggplant"]:
        emb = mc.embedder.embed_one(text)
        mc.storage.insert(Memory(text=text, embedding=emb))

    result = mc._recall("apple", k=3)
    assert len(result) == 3
    assert result[0].text == "apple banana cherry"


def test_recall_bumps_recall_count(mc: MemGC) -> None:
    text = "callable item"
    emb = mc.embedder.embed_one(text)
    mc.storage.insert(Memory(text=text, embedding=emb))

    mc._recall("callable")
    mc._recall("callable")
    final = mc._recall("callable")

    assert len(final) == 1
    assert final[0].recall_count == 3


def test_recall_respects_k_limit(mc: MemGC) -> None:
    for i in range(10):
        text = f"item number {i}"
        emb = mc.embedder.embed_one(text)
        mc.storage.insert(Memory(text=text, embedding=emb))

    result = mc._recall("item", k=3)
    assert len(result) == 3


def test_recall_skips_archived(mc: MemGC) -> None:
    for i, text in enumerate(["alpha keeper", "beta tossed"]):
        emb = mc.embedder.embed_one(text)
        m = Memory(text=text, embedding=emb)
        mc.storage.insert(m)
        if i == 1:
            mc.storage.archive(m.id)

    result = mc._recall("alpha", k=10)
    assert len(result) == 1
    assert result[0].text == "alpha keeper"
