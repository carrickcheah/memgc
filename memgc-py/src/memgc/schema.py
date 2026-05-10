"""Memory schema — atomic stored rows + Answer return type."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import UTC, datetime
from hashlib import sha1
from typing import Literal
from uuid import uuid4

from pydantic import BaseModel, Field

EMBEDDING_DIM = 1024  # BAAI/bge-m3 dense head (default since Fix #8)
# Was 3072 (Azure text-embedding-3-large) before the swap to local bge-m3.
# Existing DBs from before this commit have a vec_memory column sized for
# 3072 floats; they MUST be wiped + re-ingested under the new dim. The
# bench script does this automatically on default ingest path.

Status = Literal["active", "archived"]


class Memory(BaseModel):
    """One atomic memory row.

    The same fields are persisted in SQLite (table ``memory``), the embedding
    in ``vec_memory`` (sqlite-vec), and the searchable text in ``fts_memory``
    (FTS5).
    """

    id: str = Field(default_factory=lambda: str(uuid4()))
    text: str
    speaker: str | None = None
    date: str | None = None
    created_at: str = Field(default_factory=lambda: datetime.now(UTC).isoformat())
    hash: str = ""
    status: Status = "active"
    version: int = 1
    lineage_id: str = ""
    recall_count: int = 0
    last_recalled_at: str | None = None
    embedding: list[float] | None = None

    def model_post_init(self, _ctx: object, /) -> None:
        if not self.hash:
            self.hash = sha1(self.text.encode("utf-8")).hexdigest()
        if not self.lineage_id:
            self.lineage_id = self.id


@dataclass(frozen=True)
class Answer:
    """Return value of ``MemGC.answer()`` — synthesized text plus evidence.

    Attributes:
        text: The synthesized answer string.
        memories: The supporting memories used as evidence.
        elapsed_s: Wall-clock seconds for the call.
        tokens: ``{"input": int, "output": int}`` LLM token usage.

    ``__str__`` returns ``text`` so callers can use the object as a string
    directly (``str(answer)``, ``f"{answer}"``, ``print(answer)``).
    """

    text: str
    memories: list[Memory] = field(default_factory=list)
    elapsed_s: float = 0.0
    tokens: dict[str, int] = field(default_factory=lambda: {"input": 0, "output": 0})

    def __str__(self) -> str:
        return self.text
