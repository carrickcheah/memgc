"""C3 regression: on_event callback must fire once per phase boundary."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from memgc import MemGC
from memgc.dream import DreamEvent
from memgc.llm.base import ChatResponse
from memgc.schema import Memory


class _Llm:
    def chat(self, messages, *, response_format=None, temperature=0.0):
        prompt = "\n".join(m.content for m in messages)
        if "new_facts" in prompt:
            return ChatResponse(
                content=json.dumps({"new_facts": []}), input_tokens=10, output_tokens=5
            )
        return ChatResponse(
            content=json.dumps({"decision": "KEEP", "reason": "ok"}),
            input_tokens=10,
            output_tokens=5,
        )


class _Emb:
    def embed_one(self, text):
        h = hashlib.sha1(text.encode()).digest()
        out = []
        while len(out) < 1024:
            for b in h:
                out.append(b/255.0)
                if len(out) >= 1024:
                    break
        return out[:1024]
    def embed(self, texts):
        return [self.embed_one(t) for t in texts]


def test_on_event_callback_fires_per_phase(tmp_path: Path) -> None:
    events: list[DreamEvent] = []
    def cb(ev: DreamEvent) -> None:
        events.append(ev)

    with MemGC.open(tmp_path / "s.db", embedder=_Emb(), llm=_Llm()) as mc:
        mc.storage.insert(Memory(text="x", embedding=_Emb().embed_one("x")))
        dream = mc.dreaming(into=tmp_path / "o.db", on_event=cb)

    assert dream.status == "completed", dream.error
    phases = {(e.phase, e.sub_phase) for e in events}
    # At minimum, phases 0, 1, 2, and 6 must fire
    assert ("light", 0) in phases, f"phase 0 copy event missing; got {phases}"
    assert ("light", 1) in phases, "phase 1 load event missing"
    assert ("light", 2) in phases, "phase 2 score event missing"
    assert ("deep", 6) in phases, "phase 6 commit event missing"
    # Every event has non-negative elapsed_s + non-empty summary
    for ev in events:
        assert ev.elapsed_s >= 0.0
        assert ev.summary, f"event {ev.phase}.{ev.sub_phase} has empty summary"


def test_on_event_callback_exception_does_not_crash_pipeline(tmp_path: Path) -> None:
    """A buggy callback should never crash dreaming()."""
    def bad_cb(ev: DreamEvent) -> None:
        raise RuntimeError("user callback bug")

    with MemGC.open(tmp_path / "s.db", embedder=_Emb(), llm=_Llm()) as mc:
        mc.storage.insert(Memory(text="x", embedding=_Emb().embed_one("x")))
        dream = mc.dreaming(into=tmp_path / "o.db", on_event=bad_cb)
    assert dream.status == "completed"  # pipeline still completes despite callback errors
