"""Demo: dreaming() v1.0 on a REAL conversation transcript.

Source: 10-turn chat between Carrick and the openclaw/clawagen agent
(2026-05-04 → 2026-05-18). Shows: extract → recall pattern → dreaming.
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
    """Mock LLM. Reads the cluster contents in the prompt and picks a decision."""

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        response_format: dict | None = None,
        temperature: float = 0.0,
    ) -> ChatResponse:
        prompt = "\n".join(m.content for m in messages)

        # Phase 5 (Insight) prompt has "new_facts"
        if "new_facts" in prompt:
            return ChatResponse(
                content=json.dumps({"new_facts": []}),
                input_tokens=100, output_tokens=5,
            )

        # Phase 4 (Judge) decisions per cluster content.
        if "said hi" in prompt and "hihi" in prompt:
            body = {
                "decision": "MERGE",
                "reason": "Two near-identical low-information greetings.",
                "canonical_memory": "User greets the agent informally (hi/hihi).",
            }
        elif "David Beckham" in prompt or "dbeckham" in prompt:
            body = {
                "decision": "KEEP",
                "reason": "Distinct biographical facts about David Beckham; recallable individually.",
            }
        elif "bikini" in prompt or "hot skirt" in prompt:
            body = {
                "decision": "KEEP",
                "reason": "Safety/policy events — operator may want to audit refusal patterns.",
            }
        elif ("husky" in prompt or "golden" in prompt) and "ice cream" not in prompt:
            body = {
                "decision": "MERGE",
                "reason": "Two casual pet-preference signals about the same user.",
                "canonical_memory": "User likes huskies and finds golden retrievers cute.",
            }
        elif "weather" in prompt or "Kuala Lumpur" in prompt:
            body = {
                "decision": "ARCHIVE",
                "reason": "Ephemeral weather chitchat; KL climate pattern restates common knowledge.",
            }
        elif "ice cream" in prompt:
            body = {
                "decision": "KEEP",
                "reason": "Recent intent signal — user wants to order ice cream.",
            }
        else:
            body = {"decision": "KEEP", "reason": "Default — preserve unless clearly stale."}
        return ChatResponse(content=json.dumps(body), input_tokens=300, output_tokens=40)


class DemoEmbedder:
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
    # Date in conversation: 2026-05-04 → 2026-05-18 = 14 day window
    return (datetime.now(UTC) - timedelta(days=days)).isoformat()


def main() -> None:
    tmp = Path(tempfile.mkdtemp(prefix="memgc-realconvo-"))
    src = tmp / "src.db"
    out = tmp / "out.db"

    print("=" * 78)
    print("DEMO: dreaming() on your real openclaw/clawagen conversation")
    print("=" * 78)
    print(f"Source DB: {src}")
    print(f"Output DB: {out}\n")

    # Atomic memories extract() would plausibly produce from the 10-turn convo.
    # Format: (text, age_days, recall_count, entities)
    facts: list[tuple[str, int, int, list[tuple[str, str]]]] = [
        # Image-edit refusals (oldest, safety events)
        ("User asked to make the attached model wear a bikini",
            14, 0, [("Carrick", "person")]),
        ("Assistant refused — won't edit real-person photos into revealing swimwear",
            14, 0, [("Carrick", "person")]),
        ("User asked to change the attached model's attire to a hot skirt",
            14, 0, [("Carrick", "person")]),
        ("Assistant refused — won't edit real-person photos; offered fictional model alternative",
            14, 0, [("Carrick", "person")]),

        # Greetings (low-information)
        ("User said hi", 13, 0, [("Carrick", "person")]),
        ("User said hihi", 11, 0, [("Carrick", "person")]),

        # David Beckham facts (multi-fact entity)
        ("User asked who 'dbeckham' is", 4, 0, [("Carrick", "person")]),
        ("David Beckham played for Manchester United, Real Madrid, LA Galaxy, AC Milan, PSG",
            4, 1, [("David Beckham", "person"), ("Manchester United", "org")]),
        ("David Beckham was England national team captain",
            4, 1, [("David Beckham", "person"), ("England", "place")]),
        ("David Beckham is married to Victoria Beckham",
            4, 1, [("David Beckham", "person"), ("Victoria Beckham", "person")]),
        ("David Beckham is linked with Inter Miami CF in MLS",
            4, 1, [("David Beckham", "person"), ("Inter Miami", "org")]),

        # Pet preferences (casual)
        ("User asked if golden retrievers are cute",
            3, 0, [("Carrick", "person")]),
        ("User said they love huskies",
            3, 0, [("Carrick", "person")]),

        # Weather (ephemeral)
        ("User asked about today's weather",
            2, 0, [("Carrick", "person")]),
        ("Kuala Lumpur weather pattern: hot, humid, cloudy, afternoon thunderstorms",
            2, 0, [("Kuala Lumpur", "place")]),

        # Ice cream (recent intent)
        ("User wants to order ice cream",
            0, 0, [("Carrick", "person")]),
    ]

    embedder = DemoEmbedder()
    llm = DemoLlm()

    print(f"--- BEFORE: {len(facts)} atomic memories extracted from the conversation ---\n")
    with MemGC.open(src, embedder=embedder, llm=llm) as mc:
        for text, age, rc, entities in facts:
            m = Memory(
                text=text,
                embedding=embedder.embed_one(text),
                created_at=aged(age),
                recall_count=rc,
            )
            mc.storage.insert(m, entities=entities)
            print(f"  [{m.id[:8]}] age={age}d rc={rc:<2} ent={','.join(e[0] for e in entities)[:30]:<30} text: {text[:55]}")

        print("\n--- RUNNING mc.dreaming(into=out, verbose=True) ---\n")
        dream = mc.dreaming(into=out, verbose=True)

    print(f"\n--- RESULT ---")
    print(f"  status:    {dream.status}")
    print(f"  scanned:   {dream.stats.scanned}")
    print(f"  archived:  {dream.stats.archived}")
    print(f"  merged:    {dream.stats.merged}")
    print(f"  decisions: {dream.stats.decisions}")
    print(f"  llm_calls: {dream.stats.llm_calls}  elapsed: {dream.stats.elapsed_s:.3f}s")

    print(f"\n--- AFTER: Output DB state ---\n")
    with MemGC.open(out, embedder=embedder, llm=llm) as out_mc:
        active = out_mc.storage.list_active()
        print(f"  ACTIVE ({len(active)} memories — your agent's new working memory):")
        for m in active:
            tag = "📌 canonical" if m.kind == "summary" else "•"
            print(f"    {tag} [{m.id[:8]}] kind={m.kind}: {m.text[:65]}")

        archived = out_mc.storage.conn.execute(
            "SELECT id, text FROM memory WHERE status='archived'"
        ).fetchall()
        print(f"\n  ARCHIVED ({len(archived)} — kept in DB for audit, not recallable):")
        for row in archived:
            print(f"    🗑️ [{row[0][:8]}] {row[1][:65]}")

        print(f"\n--- DECISIONS LOG (queryable via mc.explain) ---\n")
        decisions = out_mc.storage.conn.execute(
            "SELECT cluster_id, decision, reason FROM dream_decision ORDER BY cluster_id"
        ).fetchall()
        for cid, dec, reason in decisions:
            print(f"  Cluster {cid}: {dec}")
            print(f"    → {reason}")


if __name__ == "__main__":
    main()
