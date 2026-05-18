"""C2 regression: timeout_s parameter must actually enforce a wall-clock budget.

Pre-fix, the parameter was accepted, documented, but never enforced. A
hung LLM call would block the pipeline forever.
"""

from __future__ import annotations

import hashlib
import json
import time
from dataclasses import dataclass
from pathlib import Path

from memgc import MemGC
from memgc.dream import DreamErrorType
from memgc.llm.base import ChatResponse
from memgc.schema import Memory


@dataclass
class _SlowLlm:
    """Mock LLM that sleeps 10s on each call — used to trigger timeout."""

    def chat(self, messages, *, response_format=None, temperature=0.0):
        time.sleep(10.0)
        return ChatResponse(
            content=json.dumps({"decision": "KEEP", "reason": "delayed"}),
            input_tokens=10, output_tokens=5,
        )


class _Emb:
    def embed_one(self, text: str) -> list[float]:
        h = hashlib.sha1(text.encode("utf-8")).digest()
        out: list[float] = []
        while len(out) < 1024:
            for b in h:
                out.append(b / 255.0)
                if len(out) >= 1024:
                    break
        return out[:1024]
    def embed(self, texts):
        return [self.embed_one(t) for t in texts]


def test_dreaming_timeout_returns_failed_status(tmp_path: Path) -> None:
    """A short timeout_s with a slow LLM must return Dream(status='failed',
    error.type=TIMEOUT) rather than hanging."""
    src = tmp_path / "s.db"
    out = tmp_path / "o.db"
    emb = _Emb()

    with MemGC.open(src, embedder=emb, llm=_SlowLlm()) as mc:
        # Insert a cold row so Phase 4 actually runs (and hits the slow LLM)
        mc.storage.insert(
            Memory(
                text="cold fact",
                embedding=emb.embed_one("cold fact"),
                created_at="2024-01-01T00:00:00+00:00",
            )
        )
        t0 = time.time()
        dream = mc.dreaming(into=out, timeout_s=1.0)
        elapsed = time.time() - t0

    assert dream.status == "failed", f"expected failed; got {dream.status}"
    assert dream.error is not None
    assert dream.error.type == DreamErrorType.TIMEOUT
    # Must actually have stopped near the budget, not after the slow LLM finishes
    assert elapsed < 8.0, (
        f"timeout didn't actually fire: pipeline ran {elapsed:.1f}s (budget 1.0s)"
    )
