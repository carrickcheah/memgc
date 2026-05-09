"""SQLite + sqlite-vec storage for Memory rows.

Three tables, one DB:
  - ``memory``     — atomic facts and metadata (status, version, lineage)
  - ``vec_memory`` — sqlite-vec virtual table holding 3072-dim embeddings
  - ``fts_memory`` — FTS5 virtual table for BM25 ranking

Hybrid search fuses vector and BM25 results with Reciprocal Rank Fusion.
"""

from __future__ import annotations

import re
import sqlite3
import struct
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import sqlite_vec

from .schema import EMBEDDING_DIM, Memory

_FTS_TOKEN = re.compile(r"\w+")


def _to_fts_query(text: str) -> str:
    """Build an FTS5 OR-query that survives punctuation and reserved words.

    FTS5's implicit AND is too strict for free-text retrieval, and bare
    queries break on ``?``, parens, etc. We tokenize on word boundaries,
    wrap each token in double quotes (escapes any reserved-word semantics),
    and OR them together.
    """
    tokens = _FTS_TOKEN.findall(text.lower())
    return " OR ".join(f'"{t}"' for t in tokens) if tokens else ""


def _emb_to_bytes(embedding: list[float]) -> bytes:
    if len(embedding) != EMBEDDING_DIM:
        raise ValueError(f"expected {EMBEDDING_DIM}-dim embedding, got {len(embedding)}")
    return struct.pack(f"{EMBEDDING_DIM}f", *embedding)


def _row_to_memory(row: sqlite3.Row, embedding: list[float] | None = None) -> Memory:
    return Memory(
        id=row["id"],
        text=row["text"],
        speaker=row["speaker"],
        date=row["date"],
        created_at=row["created_at"],
        hash=row["hash"],
        status=row["status"],
        version=row["version"],
        lineage_id=row["lineage_id"],
        recall_count=row["recall_count"],
        last_recalled_at=row["last_recalled_at"],
        embedding=embedding,
    )


class Storage:
    """Persistent memgc storage backend.

    Open with ``Storage(db_path)`` — creates the file and tables if absent.
    """

    def __init__(self, db_path: str | Path) -> None:
        self.db_path = Path(db_path)
        self.conn = sqlite3.connect(self.db_path)
        self.conn.row_factory = sqlite3.Row
        self.conn.enable_load_extension(True)
        sqlite_vec.load(self.conn)
        self.conn.enable_load_extension(False)
        self._init_schema()

    def close(self) -> None:
        self.conn.close()

    def __enter__(self) -> Storage:
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    def _init_schema(self) -> None:
        cur = self.conn.cursor()
        cur.executescript(
            f"""
            CREATE TABLE IF NOT EXISTS memory (
                id TEXT PRIMARY KEY,
                text TEXT NOT NULL,
                speaker TEXT,
                date TEXT,
                created_at TEXT NOT NULL,
                hash TEXT NOT NULL UNIQUE,
                status TEXT NOT NULL DEFAULT 'active',
                version INTEGER NOT NULL DEFAULT 1,
                lineage_id TEXT NOT NULL,
                recall_count INTEGER NOT NULL DEFAULT 0,
                last_recalled_at TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_memory_speaker ON memory(speaker);
            CREATE INDEX IF NOT EXISTS idx_memory_status  ON memory(status);
            CREATE INDEX IF NOT EXISTS idx_memory_date    ON memory(date);

            CREATE VIRTUAL TABLE IF NOT EXISTS vec_memory USING vec0(
                id TEXT PRIMARY KEY,
                embedding FLOAT[{EMBEDDING_DIM}]
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS fts_memory USING fts5(
                id UNINDEXED,
                text,
                tokenize='porter'
            );
            """
        )
        self.conn.commit()

    def insert(self, memory: Memory) -> None:
        if memory.embedding is None:
            raise ValueError("Memory.embedding is required for insert")
        cur = self.conn.cursor()
        try:
            cur.execute(
                """
                INSERT INTO memory (
                    id, text, speaker, date, created_at, hash,
                    status, version, lineage_id, recall_count, last_recalled_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    memory.id,
                    memory.text,
                    memory.speaker,
                    memory.date,
                    memory.created_at,
                    memory.hash,
                    memory.status,
                    memory.version,
                    memory.lineage_id,
                    memory.recall_count,
                    memory.last_recalled_at,
                ),
            )
            cur.execute(
                "INSERT INTO vec_memory (id, embedding) VALUES (?, ?)",
                (memory.id, _emb_to_bytes(memory.embedding)),
            )
            cur.execute(
                "INSERT INTO fts_memory (id, text) VALUES (?, ?)",
                (memory.id, memory.text),
            )
            self.conn.commit()
        except sqlite3.IntegrityError:
            self.conn.rollback()
            raise

    def get_by_id(self, id_: str) -> Memory | None:
        row = self.conn.execute("SELECT * FROM memory WHERE id = ?", (id_,)).fetchone()
        return _row_to_memory(row) if row else None

    def get_many_by_ids(self, ids: list[str]) -> list[Memory]:
        """Batch fetch by ID list; preserves input order, drops missing IDs."""
        if not ids:
            return []
        placeholders = ",".join("?" * len(ids))
        rows = self.conn.execute(
            f"SELECT * FROM memory WHERE id IN ({placeholders})", ids
        ).fetchall()
        by_id = {r["id"]: _row_to_memory(r) for r in rows}
        return [by_id[i] for i in ids if i in by_id]

    def exists_by_hash(self, hash_: str) -> bool:
        """Return True if any row (active or archived) has this content hash."""
        row = self.conn.execute("SELECT 1 FROM memory WHERE hash = ? LIMIT 1", (hash_,)).fetchone()
        return row is not None

    def list_active(self) -> list[Memory]:
        """Return all active memory rows (used by sweep for decay scoring)."""
        rows = self.conn.execute(
            "SELECT * FROM memory WHERE status = 'active'"
        ).fetchall()
        return [_row_to_memory(r) for r in rows]

    def search_vec(
        self,
        query_embedding: list[float],
        k: int,
        *,
        speaker: str | None = None,
    ) -> list[tuple[str, float]]:
        if speaker is None:
            sql = """
                SELECT v.id AS id, v.distance AS distance
                FROM vec_memory v
                JOIN memory m ON m.id = v.id
                WHERE v.embedding MATCH ?
                  AND k = ?
                  AND m.status = 'active'
                ORDER BY v.distance
                """
            params: tuple[Any, ...] = (_emb_to_bytes(query_embedding), k)
        else:
            sql = """
                SELECT v.id AS id, v.distance AS distance
                FROM vec_memory v
                JOIN memory m ON m.id = v.id
                WHERE v.embedding MATCH ?
                  AND k = ?
                  AND m.status = 'active'
                  AND m.speaker = ?
                ORDER BY v.distance
                """
            params = (_emb_to_bytes(query_embedding), k, speaker)
        rows = self.conn.execute(sql, params).fetchall()
        return [(r["id"], r["distance"]) for r in rows]

    def search_bm25(
        self,
        query_text: str,
        k: int,
        *,
        speaker: str | None = None,
    ) -> list[tuple[str, float]]:
        fts_query = _to_fts_query(query_text)
        if not fts_query:
            return []
        if speaker is None:
            sql = """
                SELECT f.id AS id, bm25(fts_memory) AS rank
                FROM fts_memory f
                JOIN memory m ON m.id = f.id
                WHERE fts_memory MATCH ?
                  AND m.status = 'active'
                ORDER BY rank
                LIMIT ?
                """
            params: tuple[Any, ...] = (fts_query, k)
        else:
            sql = """
                SELECT f.id AS id, bm25(fts_memory) AS rank
                FROM fts_memory f
                JOIN memory m ON m.id = f.id
                WHERE fts_memory MATCH ?
                  AND m.status = 'active'
                  AND m.speaker = ?
                ORDER BY rank
                LIMIT ?
                """
            params = (fts_query, speaker, k)
        rows = self.conn.execute(sql, params).fetchall()
        return [(r["id"], -r["rank"]) for r in rows]

    def search_hybrid(
        self,
        query_embedding: list[float],
        query_text: str,
        k: int,
        rrf_k: int = 60,
        *,
        speaker: str | None = None,
    ) -> list[tuple[str, float]]:
        vec_results = self.search_vec(query_embedding, k * 2, speaker=speaker)
        bm25_results = self.search_bm25(query_text, k * 2, speaker=speaker)
        scores: dict[str, float] = {}
        for rank, (id_, _) in enumerate(vec_results):
            scores[id_] = scores.get(id_, 0.0) + 1.0 / (rrf_k + rank + 1)
        for rank, (id_, _) in enumerate(bm25_results):
            scores[id_] = scores.get(id_, 0.0) + 1.0 / (rrf_k + rank + 1)
        ranked = sorted(scores.items(), key=lambda kv: -kv[1])
        return ranked[:k]

    def archive(self, id_: str) -> None:
        self.conn.execute(
            "UPDATE memory SET status = 'archived' WHERE id = ?", (id_,)
        )
        self.conn.commit()

    def touch_recall(self, ids: list[str]) -> None:
        if not ids:
            return
        now = datetime.now(UTC).isoformat()
        self.conn.executemany(
            """
            UPDATE memory
               SET recall_count = recall_count + 1,
                   last_recalled_at = ?
             WHERE id = ?
            """,
            [(now, id_) for id_ in ids],
        )
        self.conn.commit()
