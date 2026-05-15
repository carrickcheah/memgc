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
MemoryKind = Literal["extracted", "summary", "insight", "narrative"]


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
    kind: MemoryKind = "extracted"
    promoted_at: str | None = None
    importance: float | None = None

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


@dataclass(frozen=True)
class RecallSignals:
    """Aggregated recall signals for one memory used by dreaming's score model.

    - avg_cosine:       mean cosine score across all logged recalls
    - distinct_queries: COUNT(DISTINCT query_hash) — query-diversity signal
    - total_hits:       COUNT(*) — total recall events (debug-only signal)
    """

    avg_cosine: float
    distinct_queries: int
    total_hits: int


@dataclass(frozen=True)
class DreamStats:
    """Return value of ``MemGC.dreaming()``.

    Replaces the bare ``int`` return that ``dreaming()`` had through v0.3.x.
    Operators get the full picture of one dreaming call without follow-up
    queries: how many rows were scanned, how many were archived (and which
    ones by ID), wall-clock cost, and the threshold/half-life used.

    Attributes:
        scanned:        Total active rows examined.
        archived:       Rows whose status flipped to 'archived'
                        (or *would* have, if ``dry_run`` is True).
        kept:           ``scanned - archived``.
        elapsed_s:      Wall-clock seconds for the call.
        threshold:      The survival threshold used (echoed back for log
                        clarity).
        half_life_days: The half-life used (echoed back for log clarity).
        archived_ids:   IDs of the archived rows. Empty when ``archived == 0``.
        dry_run:        True when no DB writes were performed (preview mode).

    ``__str__`` returns a single line suitable for stdout logging.
    """

    scanned: int
    archived: int
    kept: int
    elapsed_s: float
    threshold: float
    half_life_days: float
    archived_ids: list[str] = field(default_factory=list)
    dry_run: bool = False

    def __str__(self) -> str:
        mode = " (dry-run)" if self.dry_run else ""
        return (
            f"dreaming{mode}: scanned={self.scanned} archived={self.archived} "
            f"kept={self.kept} elapsed={self.elapsed_s:.3f}s "
            f"(threshold={self.threshold} half_life={self.half_life_days}d)"
        )


@dataclass(frozen=True)
class GateResult:
    name: str
    threshold: float | int
    actual: float | int
    passes: bool


@dataclass(frozen=True)
class MemoryExplanation:
    """Per-memory score breakdown + gate evaluation. Returned by mc.explain()."""

    memory: Memory
    score_components: dict[str, float]
    weighted_score: float
    gates: dict[str, GateResult]
    would_archive: bool
    last_dream_decision: str | None = None
    last_dream_reason: str | None = None
    last_dreamed_at: str | None = None
    related: list[Memory] = field(default_factory=list)
    ambiguous: bool = False


@dataclass(frozen=True)
class HealthReport:
    """Return value of ``MemGC.health()`` — DB state + optional probes.

    Attributes:
        db_path:                  Absolute path to the SQLite file.
        schema_version:           Internal schema version tag.
        active_count:             Active extracted/summary memories.
        archived_count:           Archived memories.
        promoted_count:           Memories with ``promoted_at`` set.
        pending_insight_count:    Memories with ``kind='insight'``.
        last_dream_at:            ISO timestamp of the last dream_log entry,
                                  or None if no dreaming pass has run.
        embedding_dim:            Configured embedding dimension.
        embedding_roundtrip_ms:   Wall-clock ms for one embed_one call.
                                  None when ``deep=False``.
        vec_index_healthy:        True if vec_memory table is readable.
                                  None when ``deep=False``.
        fts_index_healthy:        True if fts_memory table is readable.
                                  None when ``deep=False``.
        fixed:                    List of repair descriptions applied when
                                  ``fix=True``. Empty on a clean DB.
    """

    db_path: str
    schema_version: int
    active_count: int
    archived_count: int
    promoted_count: int
    pending_insight_count: int
    last_dream_at: str | None
    embedding_dim: int
    embedding_roundtrip_ms: float | None = None
    vec_index_healthy: bool | None = None
    fts_index_healthy: bool | None = None
    fixed: list[str] = field(default_factory=list)
