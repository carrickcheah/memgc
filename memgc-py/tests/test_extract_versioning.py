"""Gap B fix: extract() bumps Memory.version on dedup-merge."""

from __future__ import annotations

from memgc import MemGC
from memgc.extract import extract

from .conftest import MockLlm


def test_extract_bumps_version_on_duplicate_hash(mc: MemGC) -> None:
    """When extract sees the same fact a second time, the existing row's
    version goes 1 -> 2 (consolidation signal arrives)."""
    llm = MockLlm("Alice: loves hiking on weekends")
    messages = [{"speaker": "Alice", "text": "I love hiking on weekends."}]

    ids_a = extract(messages, llm=llm, embedder=mc.embedder, storage=mc.storage,
                    session_date="2026-01-01")
    assert len(ids_a) == 1
    first_id = ids_a[0]
    first_version = mc.storage.get_by_id(first_id).version
    assert first_version == 1

    # Re-ingest the same content — should dedup via hash + bump version
    ids_b = extract(messages, llm=llm, embedder=mc.embedder, storage=mc.storage,
                    session_date="2026-01-02")
    # No new row inserted (dedup)
    assert ids_b == []
    # Same row still present
    assert first_id in [m.id for m in mc.storage.list_active()]
    bumped_version = mc.storage.get_by_id(first_id).version
    assert bumped_version == 2, f"expected version=2 after second extract, got {bumped_version}"


def test_extract_no_bump_on_distinct_facts(mc: MemGC) -> None:
    """Distinct facts get separate rows; neither version increments."""
    llm_a = MockLlm("Alice: loves hiking")
    llm_b = MockLlm("Alice: loves coffee")
    messages_a = [{"speaker": "Alice", "text": "I love hiking."}]
    messages_b = [{"speaker": "Alice", "text": "I love coffee."}]
    extract(messages_a, llm=llm_a, embedder=mc.embedder, storage=mc.storage,
            session_date="2026-01-01")
    extract(messages_b, llm=llm_b, embedder=mc.embedder, storage=mc.storage,
            session_date="2026-01-02")
    versions = [m.version for m in mc.storage.list_active()]
    assert all(v == 1 for v in versions)
