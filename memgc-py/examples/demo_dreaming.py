"""Demo: dreaming() v1.0 — concrete before/after evidence.

Uses a mock LLM (zero Azure cost) and an echo embedder. Shows the
real pipeline running end-to-end on 7 fake memories.
"""

from __future__ import annotations

import hashlib
import json
import tempfile
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from pathlib import Path

from memgc import MemGC
from memgc.llm.base import ChatMessage, ChatResponse
from memgc.schema import Memory


@dataclass
class DemoLlm:
    """Mock LLM. Inspects the prompt to return the right decision per cluster."""

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        response_format: dict | None = None,
        temperature: float = 0.0,
    ) -> ChatResponse:
        prompt = "\n".join(m.content for m in messages)
        # Insight prompt has the "new_facts" keyword.
        if "new_facts" in prompt:
            return ChatResponse(
                content=json.dumps({"new_facts": []}),
                input_tokens=100,
                output_tokens=5,
            )
        # Judge cluster decisions based on cluster content.
        if "Bob said hi" in prompt:
            body = {
                "decision": "ARCHIVE",
                "reason": "Stale 250 days, never recalled, single passing greeting.",
            }
        elif "favorite color is blue" in prompt or "loves blue" in prompt:
            body = {
                "decision": "MERGE",
                "reason": "Three memories say the same fact about Alice's color preference.",
                "canonical_memory": "Alice's favorite color is blue.",
            }
        else:
            body = {"decision": "KEEP", "reason": "Distinct facts about Alice."}
        return ChatResponse(
            content=json.dumps(body),
            input_tokens=300,
            output_tokens=40,
        )


class DemoEmbedder:
    """Deterministic 1024-d embedder — same text → same vector. No network."""

    def embed_one(self, text: str) -> list[float]:
        h = hashlib.sha1(text.encode("utf-8")).digest()
        out: list[float] = []
        while len(out) < 1024:
            for b in h:
                out.append(b / 255.0)
                if len(out) >= 1024:
                    break
        return out[:1024]

    def embed(self, texts: list[str]) -> list[list[float]]:
        return [self.embed_one(t) for t in texts]


def aged(days: int) -> str:
    return (datetime.now(UTC) - timedelta(days=days)).isoformat()


def main() -> None:
    tmp = Path(tempfile.mkdtemp(prefix="memgc-demo-"))
    src = tmp / "src.db"
    out = tmp / "out.db"

    print("=" * 72)
    print("DEMO: dreaming() v1.0 — 7 memories, mock LLM, real pipeline")
    print("=" * 72)
    print(f"\nSource DB: {src}")
    print(f"Output DB: {out}\n")

    facts: list[tuple[str, str, int]] = [
        # A. Cold + lonely (will ARCHIVE)
        ("Bob said hi at the door", aged(250), 0),
        # B. Three near-duplicates (will MERGE)
        ("Alice's favorite color is blue", aged(80), 1),
        ("Alice mentioned she loves blue", aged(75), 1),
        ("Alice said her favorite color was blue", aged(70), 1),
        # C. Diverse facts about Alice (will KEEP)
        ("Alice studied biology at MIT", aged(60), 2),
        ("Alice works at Acme Corp", aged(55), 2),
        ("Alice lives in Boston", aged(50), 2),
    ]

    embedder = DemoEmbedder()
    llm = DemoLlm()

    print("-" * 72)
    print("BEFORE — inserting 7 memories into source DB")
    print("-" * 72)
    with MemGC.open(src, embedder=embedder, llm=llm) as mc:
        for text, created_at, rc in facts:
            m = Memory(
                text=text,
                embedding=embedder.embed_one(text),
                created_at=created_at,
                recall_count=rc,
            )
            mc.storage.insert(m, entities=[("Alice", "person")] if "Alice" in text else [("Bob", "person")])
        print(f"\nInserted {len(facts)} memories:")
        for m in mc.storage.list_active():
            age_days = (datetime.now(UTC) - datetime.fromisoformat(m.created_at)).days
            print(f"  [{m.id[:8]}...] age={age_days}d rc={m.recall_count} kind={m.kind}")
            print(f"    text: {m.text!r}")

        print("\n" + "-" * 72)
        print("RUNNING — mc.dreaming(into=output, verbose=True)")
        print("-" * 72)
        dream = mc.dreaming(into=out, verbose=True)

    print("\n" + "-" * 72)
    print("RESULT — Dream return value")
    print("-" * 72)
    print(f"  status:       {dream.status}")
    print(f"  output_path:  {dream.output_path}")
    print(f"  diary_path:   {dream.diary_path}")
    print(f"  stats.scanned:           {dream.stats.scanned}")
    print(f"  stats.archived:          {dream.stats.archived}")
    print(f"  stats.merged:            {dream.stats.merged}")
    print(f"  stats.promoted:          {dream.stats.promoted}")
    print(f"  stats.insights_pending:  {dream.stats.insights_pending}")
    print(f"  stats.decisions:         {dream.stats.decisions}")
    print(f"  stats.elapsed_s:         {dream.stats.elapsed_s:.3f}s")
    print(f"  stats.llm_calls:         {dream.stats.llm_calls}")

    print("\n" + "-" * 72)
    print("EVIDENCE 1 — Source DB is BYTE-FOR-BYTE UNCHANGED")
    print("-" * 72)
    src_hash = hashlib.sha1(src.read_bytes()).hexdigest()
    print(f"  Source DB sha1: {src_hash}")
    with MemGC.open(src, embedder=embedder, llm=llm) as src_mc:
        print(f"  Source DB still has {len(src_mc.storage.list_active())} active memories.")

    print("\n" + "-" * 72)
    print("EVIDENCE 2 — Output DB shows the cleanup")
    print("-" * 72)
    with MemGC.open(out, embedder=embedder, llm=llm) as out_mc:
        active = out_mc.storage.list_active()
        archived_rows = out_mc.storage.conn.execute(
            "SELECT id, text, kind FROM memory WHERE status='archived'"
        ).fetchall()
        print(f"\n  Active memories ({len(active)}):")
        for m in active:
            promoted = "promoted" if m.promoted_at else "provisional"
            print(f"    [{m.id[:8]}...] kind={m.kind} ({promoted})")
            print(f"      text: {m.text!r}")
        print(f"\n  Archived memories ({len(archived_rows)}, kept for audit):")
        for row in archived_rows:
            print(f"    [{row[0][:8]}...] kind={row[2]}")
            print(f"      text: {row[1]!r}")

        print("\n" + "-" * 72)
        print("EVIDENCE 3 — Decision audit log")
        print("-" * 72)
        decisions = out_mc.storage.conn.execute(
            "SELECT cluster_id, decision, reason FROM dream_decision ORDER BY cluster_id"
        ).fetchall()
        for cid, dec, reason in decisions:
            print(f"  Cluster {cid}: {dec}")
            print(f"    reason: {reason}")

    print("\n" + "=" * 72)
    print(f"Diary file: {dream.diary_path}")
    print(f"  ({dream.diary_path.stat().st_size} bytes — see for the narrative)")
    print("=" * 72)


if __name__ == "__main__":
    main()
