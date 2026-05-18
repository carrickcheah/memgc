"""I3 regression: MERGE archive_ids must respect PromotionGates.

A cluster of 2 memories where one has recall log entries (gate-protected):
when the Judge says MERGE, the canonical replaces the cluster — but the
member with recall history should NOT be archived because the gate protects
it (sig.total_hits >= min_recall_count=1, sig.distinct_queries >= min_unique_queries=1).

Setup arithmetic (so this test never silently passes for the wrong reason):
    - Memory age = 365 days  →  recency = exp(-ln2*365/90) ≈ 0.063
    - recall_count = 1       →  freq = log1p(1)/log1p(10) * 0.24 ≈ 0.048
    - avg_cosine = 0.0       →  relevance component = 0
    - entity_count = 2       →  conceptual = (2-1)/5 * 0.07 = 0.014
    - version = 1            →  consolidation = 0
    - Total score ≈ 0.12     →  < TAU_KEEP(0.30) → enters candidate_memories
    - total_hits = 1         →  gate total_hits(1) >= min_recall_count(1) → PASSES gate
    - distinct_queries = 1   →  gate distinct_queries(1) >= min_unique_queries(1) → PASSES gate
    - archives() = False     →  ARCHIVE path would NOT archive this member
    - Bug: MERGE path IGNORES gates and archives it anyway
"""

from __future__ import annotations

import hashlib
import json
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from pathlib import Path

from memgc import MemGC
from memgc.llm.base import ChatResponse
from memgc.schema import Memory


@dataclass
class _MergeLlm:
    def chat(self, messages, *, response_format=None, temperature=0.0):
        prompt = "\n".join(m.content for m in messages)
        if "new_facts" in prompt:
            return ChatResponse(
                content=json.dumps({"new_facts": []}), input_tokens=10, output_tokens=5
            )
        return ChatResponse(
            content=json.dumps({
                "decision": "MERGE",
                "reason": "near dupes",
                "canonical_memory": "Speaker likes blue.",
            }),
            input_tokens=100, output_tokens=20,
        )


class _Emb:
    def embed_one(self, text: str) -> list[float]:
        h = hashlib.sha1(text.encode()).digest()
        out: list[float] = []
        while len(out) < 1024:
            for b in h:
                out.append(b / 255.0)
                if len(out) >= 1024:
                    break
        return out[:1024]

    def embed(self, texts: list[str]) -> list[list[float]]:
        return [self.embed_one(t) for t in texts]


def test_merge_does_not_archive_gate_protected_member(tmp_path: Path) -> None:
    """A MERGE cluster containing a recalled member must not archive that member.

    The "hot" memory has:
    - old created_at (365 days) → score ≈ 0.12 < TAU_KEEP(0.30) → enters candidate_memories
    - recall log entry with cosine=0.0 → sig.total_hits=1, sig.distinct_queries=1
    - gates.archives(0.12, total_hits=1, distinct_queries=1) → False (gate protects it)

    Without the I3 fix, the MERGE branch extends archive_ids unconditionally,
    ignoring the gate check — the hot member gets archived incorrectly.
    """
    emb = _Emb()
    # 365-day-old memory → score < TAU_KEEP(0.30) → enters candidate_memories cluster
    old_date = (datetime.now(UTC) - timedelta(days=365)).isoformat()

    with MemGC.open(tmp_path / "s.db", embedder=emb, llm=_MergeLlm()) as mc:
        hot = Memory(
            text="Alice loves blue (hot)",
            embedding=emb.embed_one("Alice loves blue (hot)"),
            recall_count=1,
            created_at=old_date,
        )
        cold = Memory(
            text="Alice's favorite color is blue (cold)",
            embedding=emb.embed_one("Alice's favorite color is blue (cold)"),
            recall_count=0,
            created_at=old_date,
        )
        mc.storage.insert(hot, entities=[("Alice", "person"), ("blue", "thing")])
        mc.storage.insert(cold, entities=[("Alice", "person"), ("blue", "thing")])

        # Insert recall log with cosine=0.0 so avg_cosine=0 (keeps score < 0.30)
        # but total_hits=1 and distinct_queries=1 so the gate protects the hot member.
        mc.storage.conn.execute(
            "INSERT OR IGNORE INTO memory_recall_log (memory_id, query_hash, cosine, ts) "
            "VALUES (?, ?, ?, ?)",
            (hot.id, "q_abc123", 0.0, datetime.now(UTC).isoformat()),
        )
        mc.storage.conn.commit()

        dream = mc.dreaming(into=tmp_path / "o.db")

    assert dream.status == "completed", f"dreaming() failed: {dream.error}"

    with MemGC.open(tmp_path / "o.db", embedder=emb, llm=_MergeLlm()) as out_mc:
        rows = out_mc.storage.conn.execute(
            "SELECT id, status FROM memory WHERE id IN (?, ?)",
            (hot.id, cold.id),
        ).fetchall()
        statuses = {row[0]: row[1] for row in rows}
        assert statuses[hot.id] == "active", (
            f"I3 regression: hot member archived despite sig.total_hits=1 and "
            f"sig.distinct_queries=1 — PromotionGates should have protected it "
            f"in the MERGE path. statuses={statuses}"
        )
        # The cold member may be archived as part of the merge — that's expected
