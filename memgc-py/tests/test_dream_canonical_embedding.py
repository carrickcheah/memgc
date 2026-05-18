"""I4 regression: canonical merged rows must have real (non-zero) embeddings.

Without this, MERGE downgrades recall to BM25-only — single-hop questions
that depend on semantic similarity will miss the canonical entirely.
"""

from __future__ import annotations

import hashlib
import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from memgc import MemGC
from memgc.llm.base import ChatResponse
from memgc.schema import Memory


@dataclass
class _MergeLlm:
    """Mock LLM that returns MERGE for the first Judge call, then KEEP."""

    call_n: int = 0

    def chat(
        self,
        messages: list[Any],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Any = None,
    ) -> ChatResponse:
        prompt = "\n".join(
            getattr(m, "content", "") if hasattr(m, "content") else m.get("content", "")
            for m in messages
        )
        if "new_facts" in prompt:
            return ChatResponse(
                content=json.dumps({"new_facts": []}),
                input_tokens=50,
                output_tokens=5,
            )
        self.call_n += 1
        if self.call_n == 1:
            body = {
                "decision": "MERGE",
                "reason": "demo merge",
                "canonical_memory": "Speaker likes blue.",
            }
        else:
            body = {"decision": "KEEP", "reason": "demo keep"}
        return ChatResponse(
            content=json.dumps(body),
            input_tokens=200,
            output_tokens=30,
        )


class _Emb:
    """Echo embedder. Same text → same vector. Empty text → zero vector."""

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


def test_canonical_merge_row_has_nonzero_embedding(tmp_path: Path) -> None:
    """After a MERGE decision, the canonical row must have a real bge embedding,
    NOT a placeholder [0.0]*1024 (regression for I4 in the v1 review).
    """
    src = tmp_path / "src.db"
    out = tmp_path / "out.db"
    emb = _Emb()
    llm = _MergeLlm()

    with MemGC.open(src, embedder=emb, llm=llm) as mc:
        # Insert two near-duplicate memories so they cluster
        for text in ["Alice loves blue", "Alice's favorite color is blue"]:
            mc.storage.insert(
                Memory(text=text, embedding=emb.embed_one(text)),
                entities=[("Alice", "person"), ("blue", "thing")],
            )
        dream = mc.dreaming(into=out)
    assert dream.status == "completed", dream.error

    # Open the output DB and verify the canonical row has a real embedding.
    with MemGC.open(out, embedder=emb, llm=llm) as out_mc:
        row = out_mc.storage.conn.execute(
            "SELECT id, text FROM memory WHERE kind='summary' "
            "AND text LIKE '%blue%' LIMIT 1"
        ).fetchone()
        assert row is not None, "expected canonical kind='summary' row to exist"
        canonical_id = row[0]
        canonical_text = row[1]

        # Fetch the embedding from vec_memory (keyed by id TEXT PRIMARY KEY)
        vec_row = out_mc.storage.conn.execute(
            "SELECT embedding FROM vec_memory WHERE id = ?",
            (canonical_id,),
        ).fetchone()
        assert vec_row is not None, "canonical row not in vec_memory"

        # Decode: sqlite-vec stores raw float32 bytes
        import struct

        raw = vec_row[0]
        n_floats = len(raw) // 4
        vec = struct.unpack(f"{n_floats}f", raw)
        assert n_floats == 1024, f"expected 1024-dim vector, got {n_floats}"

        # Should NOT be all zeros — that's the bug
        assert not all(v == 0.0 for v in vec), (
            "I4 regression: canonical row has [0.0]*1024 placeholder embedding"
        )

        # Should match what embedder produces for the canonical text
        expected = emb.embed_one(canonical_text)
        diffs = [abs(float(a) - float(b)) for a, b in zip(vec, expected, strict=True)]
        assert max(diffs) < 1e-4, (
            f"canonical embedding doesn't match embedder output (max diff={max(diffs):.6f})"
        )
