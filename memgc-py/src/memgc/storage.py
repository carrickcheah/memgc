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
import sys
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

    def __init__(
        self,
        db_path: str | Path,
        *,
        vec_backend: str | None = None,
    ) -> None:
        """Open or create a memgc storage at ``db_path``.

        v0.3.7 P8: ``vec_backend`` selects the dense-vector store:
          - ``None`` (default): auto — Qdrant if QDRANT_URL+QDRANT_API_KEY
            env vars are set, else embedded sqlite-vec.
          - ``"qdrant"``: force Qdrant; raises if env missing.
          - ``"sqlite-vec"``: force the embedded vec0 virtual table
            (used by tests so they don't depend on a network call).

        SQLite always owns memory + entity + memory_entity + entity_edge +
        FTS5 BM25 tables; only the dense-vector ANN step swaps backends.
        """
        from .storage_qdrant import make_backend_from_env

        self.db_path = Path(db_path)
        self.conn = sqlite3.connect(self.db_path)
        self.conn.row_factory = sqlite3.Row
        self.conn.enable_load_extension(True)
        sqlite_vec.load(self.conn)
        self.conn.enable_load_extension(False)
        self._init_schema()
        self._vec_backend = make_backend_from_env(self.db_path, explicit=vec_backend)
        if self._vec_backend is not None:
            print(
                f"[memgc] vec backend: Qdrant (collection inferred from {self.db_path.name})",
                file=sys.stderr,
            )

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

            CREATE INDEX IF NOT EXISTS idx_memory_speaker  ON memory(speaker);
            CREATE INDEX IF NOT EXISTS idx_memory_status   ON memory(status);
            CREATE INDEX IF NOT EXISTS idx_memory_date     ON memory(date);

            CREATE VIRTUAL TABLE IF NOT EXISTS vec_memory USING vec0(
                id TEXT PRIMARY KEY,
                embedding FLOAT[{EMBEDDING_DIM}]
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS fts_memory USING fts5(
                id UNINDEXED,
                text,
                tokenize='porter'
            );

            CREATE TABLE IF NOT EXISTS entity (
                id   INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                type TEXT NOT NULL,
                UNIQUE(name, type)
            );

            CREATE TABLE IF NOT EXISTS memory_entity (
                memory_id TEXT NOT NULL,
                entity_id INTEGER NOT NULL,
                PRIMARY KEY(memory_id, entity_id),
                FOREIGN KEY(memory_id) REFERENCES memory(id) ON DELETE CASCADE,
                FOREIGN KEY(entity_id) REFERENCES entity(id)
            );

            CREATE TABLE IF NOT EXISTS entity_edge (
                memory_id   TEXT    NOT NULL,
                entity_id_a INTEGER NOT NULL,
                entity_id_b INTEGER NOT NULL,
                PRIMARY KEY(memory_id, entity_id_a, entity_id_b),
                FOREIGN KEY(memory_id)   REFERENCES memory(id) ON DELETE CASCADE,
                FOREIGN KEY(entity_id_a) REFERENCES entity(id),
                FOREIGN KEY(entity_id_b) REFERENCES entity(id),
                CHECK (entity_id_a < entity_id_b)
            );

            CREATE INDEX IF NOT EXISTS idx_memory_entity_eid ON memory_entity(entity_id);
            CREATE INDEX IF NOT EXISTS idx_entity_name_lower ON entity(LOWER(name));
            CREATE INDEX IF NOT EXISTS idx_entity_edge_a     ON entity_edge(entity_id_a);
            CREATE INDEX IF NOT EXISTS idx_entity_edge_b     ON entity_edge(entity_id_b);
            """
        )
        # v0.3.7 P3: wrap the three-step backfill in an explicit transaction
        # so a crash mid-backfill leaves the DB in a consistent state (all
        # three statements either all apply, or none do). All three are
        # idempotent (INSERT OR IGNORE) so re-running is always safe.
        cur.execute("BEGIN")
        try:
            # Speaker -> entity (was historically unlinked; ~50% of memories
            # invisible to entity-filtered recall before this).
            cur.execute(
                """
                INSERT OR IGNORE INTO entity (name, type)
                SELECT DISTINCT speaker, 'person'
                FROM memory
                WHERE speaker IS NOT NULL AND TRIM(speaker) != ''
                """
            )
            cur.execute(
                """
                INSERT OR IGNORE INTO memory_entity (memory_id, entity_id)
                SELECT m.id, e.id
                FROM memory m
                JOIN entity e ON e.name = m.speaker AND e.type = 'person'
                WHERE m.speaker IS NOT NULL
                """
            )
            # HyperRAG entity edges from co-occurrence. Runs AFTER the
            # speaker-as-entity step so speaker-bridged edges land too.
            cur.execute(
                """
                INSERT OR IGNORE INTO entity_edge (memory_id, entity_id_a, entity_id_b)
                SELECT a.memory_id, a.entity_id, b.entity_id
                FROM memory_entity a
                JOIN memory_entity b
                  ON a.memory_id = b.memory_id
                 AND a.entity_id < b.entity_id
                """
            )
            self.conn.commit()
        except Exception:
            self.conn.rollback()
            raise

    def insert(
        self,
        memory: Memory,
        entities: list[tuple[str, str]] | None = None,
    ) -> None:
        """Insert a memory row + its vec/fts entries + (v0.3) entity links."""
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
            # v0.3.7 P8: write the embedding to whichever vec backend is
            # active. With Qdrant default, the local vec_memory table is
            # also kept in sync so users can fall back to sqlite-vec by
            # passing vec_backend="sqlite-vec" without re-ingesting.
            cur.execute(
                "INSERT INTO vec_memory (id, embedding) VALUES (?, ?)",
                (memory.id, _emb_to_bytes(memory.embedding)),
            )
            cur.execute(
                "INSERT INTO fts_memory (id, text) VALUES (?, ?)",
                (memory.id, memory.text),
            )
            if entities:
                self._link_entities(cur, memory.id, entities)
            self.conn.commit()
        except sqlite3.IntegrityError:
            self.conn.rollback()
            raise
        if self._vec_backend is not None:
            try:
                self._vec_backend.upsert(memory.id, memory.embedding)
            except Exception as exc:
                print(
                    f"WARN: Qdrant upsert failed for {memory.id[:8]}: {exc}; "
                    f"row stored in SQLite, vec search will use sqlite-vec fallback",
                    file=sys.stderr,
                )

    def _link_entities(
        self,
        cur: sqlite3.Cursor,
        memory_id: str,
        entities: list[tuple[str, str]],
    ) -> None:
        """Upsert entities, link them to ``memory_id``, and create edges
        between every pair of entities co-occurring in this memory.

        ``entities`` is a list of ``(name, type)`` from
        ``memgc.entity.extract_entities``. Duplicates within the call are
        de-duped by ``UNIQUE(name, type)``.

        v0.3.7 HyperRAG: pairwise edges in ``entity_edge`` let ``_recall``
        traverse from the question's entities to related entities, picking
        up memories that don't lexically match the query but share an
        entity bridge (e.g. Jon → Contemporary via the festival memory).
        """
        eids: list[int] = []
        for name, ent_type in entities:
            cur.execute(
                "INSERT OR IGNORE INTO entity (name, type) VALUES (?, ?)",
                (name, ent_type),
            )
            row = cur.execute(
                "SELECT id FROM entity WHERE name = ? AND type = ?",
                (name, ent_type),
            ).fetchone()
            if row is None:
                continue
            eid = int(row["id"])
            cur.execute(
                "INSERT OR IGNORE INTO memory_entity (memory_id, entity_id) VALUES (?, ?)",
                (memory_id, eid),
            )
            eids.append(eid)
        # Pairwise edges (canonical order so PRIMARY KEY dedups symmetric pairs).
        for i, a in enumerate(eids):
            for b in eids[i + 1 :]:
                lo, hi = (a, b) if a < b else (b, a)
                if lo == hi:
                    continue
                cur.execute(
                    "INSERT OR IGNORE INTO entity_edge "
                    "(memory_id, entity_id_a, entity_id_b) VALUES (?, ?, ?)",
                    (memory_id, lo, hi),
                )

    def expand_entities_via_edges(
        self, seed_ids: list[int], *, hops: int = 1
    ) -> list[int]:
        """Return entity IDs reachable from ``seed_ids`` within ``hops`` graph hops.

        Used by ``_recall`` for HyperRAG-style multi-hop entity expansion.
        Includes the seeds themselves in the result. Default 1 hop because
        2 hops dilutes the candidate pool too much in conversational data.
        """
        if not seed_ids:
            return []
        visited: set[int] = set(seed_ids)
        frontier: set[int] = set(seed_ids)
        for _ in range(hops):
            if not frontier:
                break
            placeholders = ",".join("?" * len(frontier))
            params = list(frontier) * 2
            rows = self.conn.execute(
                f"""
                SELECT entity_id_b AS other FROM entity_edge
                  WHERE entity_id_a IN ({placeholders})
                UNION
                SELECT entity_id_a AS other FROM entity_edge
                  WHERE entity_id_b IN ({placeholders})
                """,
                params,
            ).fetchall()
            new_ids = {int(r["other"]) for r in rows} - visited
            visited |= new_ids
            frontier = new_ids
        return sorted(visited)

    def lookup_entity_ids(self, names: list[str]) -> list[int]:
        """Resolve a list of entity ``name`` strings to entity IDs.

        Case-insensitive substring lookup so question entities like ``Gina``
        match stored ``Gina's clothing store`` etc. Returns an empty list if
        no matches; that means callers can use the empty list to fall back
        to unfiltered retrieval.
        """
        if not names:
            return []
        ids: set[int] = set()
        for name in names:
            n = name.strip()
            if not n:
                continue
            rows = self.conn.execute(
                "SELECT id FROM entity WHERE LOWER(name) LIKE LOWER(?)",
                (f"%{n}%",),
            ).fetchall()
            for r in rows:
                ids.add(int(r["id"]))
        return sorted(ids)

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
        """Dense-vector KNN, then JOIN+filter against memory metadata.

        v0.3.7 P8: when a Qdrant backend is active, ANN happens there;
        otherwise the embedded sqlite-vec virtual table answers the KNN
        (P3 CTE form). Either way the post-filter for status='active' /
        speaker happens via SQLite JOIN so the same metadata semantics
        apply across backends.
        """
        # Over-fetch from the ANN to compensate for downstream filtering
        # trimming results below k.
        knn_k = min(k * 4, 200)
        if self._vec_backend is not None:
            knn_hits = self._vec_backend.search(query_embedding, knn_k)
            if not knn_hits:
                return []
            ids = [hid for hid, _ in knn_hits]
            score_by_id = dict(knn_hits)
            placeholders = ",".join("?" * len(ids))
            clauses = [f"id IN ({placeholders})", "status = 'active'"]
            params: list[Any] = list(ids)
            if speaker is not None:
                clauses.append("speaker = ?")
                params.append(speaker)
            where = " AND ".join(clauses)
            sql = f"SELECT id FROM memory WHERE {where}"
            rows = self.conn.execute(sql, tuple(params)).fetchall()
            kept = {r["id"] for r in rows}
            ranked = [(hid, score_by_id[hid]) for hid in ids if hid in kept]
            # Qdrant returns higher-better cosine similarity; convert to
            # distance-style "lower-better" to match the sqlite-vec branch
            # (1 - similarity). RRF rank ordering is unaffected.
            return [(hid, 1.0 - score) for hid, score in ranked[:k]]

        clauses_sv = ["m.status = 'active'"]
        params_sv: list[Any] = [_emb_to_bytes(query_embedding), knn_k]
        if speaker is not None:
            clauses_sv.append("m.speaker = ?")
            params_sv.append(speaker)
        where_sv = " AND ".join(clauses_sv)
        params_sv.append(k)
        sql_sv = (
            "WITH knn AS ("
            "  SELECT id, distance FROM vec_memory "
            "  WHERE embedding MATCH ? AND k = ?"
            ") "
            "SELECT v.id AS id, v.distance AS distance "
            "FROM knn v JOIN memory m ON m.id = v.id "
            f"WHERE {where_sv} "
            "ORDER BY v.distance "
            "LIMIT ?"
        )
        rows_sv = self.conn.execute(sql_sv, tuple(params_sv)).fetchall()
        return [(r["id"], r["distance"]) for r in rows_sv]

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
        clauses = ["m.status = 'active'"]
        params: list[Any] = [fts_query]
        if speaker is not None:
            clauses.append("m.speaker = ?")
            params.append(speaker)
        where = " AND ".join(clauses)
        sql = (
            "SELECT f.id AS id, bm25(fts_memory) AS rank "
            "FROM fts_memory f JOIN memory m ON m.id = f.id "
            f"WHERE fts_memory MATCH ? AND {where} "
            "ORDER BY rank LIMIT ?"
        )
        params.append(k)
        rows = self.conn.execute(sql, tuple(params)).fetchall()
        return [(r["id"], -r["rank"]) for r in rows]

    def search_hybrid(
        self,
        query_embedding: list[float],
        query_text: str,
        k: int,
        rrf_k: int = 60,
        *,
        speaker: str | None = None,
        entity_ids: list[int] | None = None,
    ) -> list[tuple[str, float]]:
        vec_results = self.search_vec(query_embedding, k * 2, speaker=speaker)
        bm25_results = self.search_bm25(query_text, k * 2, speaker=speaker)
        scores: dict[str, float] = {}
        for rank, (id_, _) in enumerate(vec_results):
            scores[id_] = scores.get(id_, 0.0) + 1.0 / (rrf_k + rank + 1)
        for rank, (id_, _) in enumerate(bm25_results):
            scores[id_] = scores.get(id_, 0.0) + 1.0 / (rrf_k + rank + 1)
        # Optional entity filter — only keep rows that match at least one
        # of the provided entity ids. Empty list means "no filter".
        if entity_ids:
            allowed = self._memory_ids_with_entities(entity_ids)
            scores = {mid: s for mid, s in scores.items() if mid in allowed}
        ranked = sorted(scores.items(), key=lambda kv: -kv[1])
        return ranked[:k]

    def _memory_ids_with_entities(self, entity_ids: list[int]) -> set[str]:
        if not entity_ids:
            return set()
        placeholders = ",".join("?" * len(entity_ids))
        rows = self.conn.execute(
            f"SELECT DISTINCT memory_id FROM memory_entity "
            f"WHERE entity_id IN ({placeholders})",
            entity_ids,
        ).fetchall()
        return {r["memory_id"] for r in rows}

    def archive(self, id_: str) -> None:
        self.conn.execute(
            "UPDATE memory SET status = 'archived' WHERE id = ?", (id_,)
        )
        self.conn.commit()
        # v0.3.7 P8: Qdrant doesn't carry status, so archived rows would
        # still surface in ANN. Delete from the vector backend to match
        # SQLite semantics. (sqlite-vec branch filters via JOIN already.)
        if self._vec_backend is not None:
            try:
                self._vec_backend.delete(id_)
            except Exception as exc:
                print(
                    f"WARN: Qdrant delete failed for archived {id_[:8]}: {exc}",
                    file=sys.stderr,
                )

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
