"""mc.health(deep, fix) — probe DB + optional repairs."""

from __future__ import annotations

import time
from typing import TYPE_CHECKING

from .schema import EMBEDDING_DIM, HealthReport

if TYPE_CHECKING:
    from .memgc import MemGC


def health(mc: MemGC, *, deep: bool = False, fix: bool = False) -> HealthReport:
    """Probe the DB and optionally repair stale state."""
    conn = mc.storage.conn
    active = conn.execute(
        "SELECT COUNT(*) FROM memory WHERE status = 'active' AND kind IN ('extracted', 'summary')"
    ).fetchone()[0]
    archived = conn.execute(
        "SELECT COUNT(*) FROM memory WHERE status = 'archived'"
    ).fetchone()[0]
    promoted = conn.execute(
        "SELECT COUNT(*) FROM memory WHERE promoted_at IS NOT NULL"
    ).fetchone()[0]
    pending_insight = conn.execute(
        "SELECT COUNT(*) FROM memory WHERE kind = 'insight'"
    ).fetchone()[0]
    last_dream_row = conn.execute(
        "SELECT MAX(ended_at) FROM dream_log"
    ).fetchone()
    last_dream_at = last_dream_row[0] if last_dream_row else None

    rt_ms: float | None = None
    vec_ok: bool | None = None
    fts_ok: bool | None = None
    if deep:
        t0 = time.perf_counter()
        _ = mc.embedder.embed_one("health probe ping")
        rt_ms = (time.perf_counter() - t0) * 1000.0
        # Vec probe: SELECT 1 FROM vec_memory LIMIT 1
        try:
            conn.execute("SELECT 1 FROM vec_memory LIMIT 1").fetchone()
            vec_ok = True
        except Exception:
            vec_ok = False
        try:
            conn.execute("SELECT 1 FROM fts_memory LIMIT 1").fetchone()
            fts_ok = True
        except Exception:
            fts_ok = False

    fixed: list[str] = []
    if fix:
        # Normalize timezone-naive timestamps on legacy DBs.
        # SQLite stored values look like '2024-06-01T12:00:00'  (no tz)
        # or '2024-06-01T12:00:00+00:00' (aware). Add '+00:00' if missing.
        rows = conn.execute(
            "SELECT id, created_at FROM memory "
            "WHERE created_at NOT LIKE '%+%' AND created_at NOT LIKE '%Z'"
        ).fetchall()
        for r in rows:
            new_ts = r[1] + "+00:00" if "T" in r[1] else r[1]
            if new_ts != r[1]:
                conn.execute(
                    "UPDATE memory SET created_at = ? WHERE id = ?",
                    (new_ts, r[0]),
                )
                fixed.append(f"normalized created_at for {r[0]}")
        if fixed:
            conn.commit()

    return HealthReport(
        db_path=str(mc.db_path),
        schema_version=1,
        active_count=int(active),
        archived_count=int(archived),
        promoted_count=int(promoted),
        pending_insight_count=int(pending_insight),
        last_dream_at=last_dream_at,
        embedding_dim=EMBEDDING_DIM,
        embedding_roundtrip_ms=rt_ms,
        vec_index_healthy=vec_ok,
        fts_index_healthy=fts_ok,
        fixed=fixed,
    )
