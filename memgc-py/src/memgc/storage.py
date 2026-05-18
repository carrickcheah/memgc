"""SQLite + sqlite-vec storage for Memory rows.

Three tables, one DB:
  - ``memory``     — atomic facts and metadata (status, version, lineage)
  - ``vec_memory`` — sqlite-vec virtual table; column dim = ``EMBEDDING_DIM``
                    (1024 since Fix #8 / BAAI/bge-m3; was 3072 for Azure
                    text-embedding-3-large)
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

from .schema import EMBEDDING_DIM, Memory, RecallSignals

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
        kind=row["kind"],
        promoted_at=row["promoted_at"],
        importance=row["importance"],
    )


class Storage:
    """Persistent memgc storage backend.

    Open with ``Storage(db_path)`` — creates the file and tables if absent.
    """

    def __init__(self, db_path: str | Path) -> None:
        self.db_path = Path(db_path)
        # check_same_thread=False allows concurrent reads from multiple
        # worker threads (used by the bench harness's --concurrency mode).
        # SQLite is thread-safe at the C level; the Python guard is overly
        # conservative for our usage pattern (mostly read, plus careful
        # writes under PRISM's own locks).
        self.conn = sqlite3.connect(self.db_path, check_same_thread=False)
        self.conn.row_factory = sqlite3.Row
        self.conn.enable_load_extension(True)
        sqlite_vec.load(self.conn)
        self.conn.enable_load_extension(False)
        # v1.0a2 fix: enable FK enforcement — schema declares FKs (dream_decision →
        # dream_log, memory_provenance → memory/session) but SQLite has FK
        # enforcement OFF by default.
        self.conn.execute("PRAGMA foreign_keys = ON")
        self._init_schema()

    def close(self) -> None:
        self.conn.close()

    def clone_to_path(self, dst_path: str | Path) -> None:
        """Copy this DB to ``dst_path`` byte-for-byte using SQLite's online
        BACKUP API. Used by ``mc.dreaming(into=...)`` (v1.0) to materialize
        the output DB without ever mutating ``self``.

        Raises ``FileExistsError`` if ``dst_path`` already exists.

        The output DB is openable as a regular Storage; existing
        connection on ``self`` is not affected.
        """
        dst = Path(dst_path)
        if dst.exists():
            raise FileExistsError(f"destination already exists: {dst}")
        dst.parent.mkdir(parents=True, exist_ok=True)
        # Use SQLite's online backup — atomic, faster than a file copy
        # because it avoids copying journal/WAL pages mid-write.
        dst_conn = sqlite3.connect(str(dst))
        try:
            with dst_conn:
                self.conn.backup(dst_conn)
        finally:
            dst_conn.close()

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

            CREATE TABLE IF NOT EXISTS session (
                id              TEXT PRIMARY KEY,
                started_at      TEXT NOT NULL,
                speaker_a       TEXT,
                speaker_b       TEXT,
                extracted_at    TEXT,
                archived_at     TEXT
            );

            CREATE TABLE IF NOT EXISTS session_message (
                session_id      TEXT NOT NULL REFERENCES session(id),
                idx             INTEGER NOT NULL,
                speaker         TEXT,
                date            TEXT,
                text            TEXT NOT NULL,
                PRIMARY KEY (session_id, idx)
            );

            CREATE INDEX IF NOT EXISTS idx_session_message_session
                ON session_message(session_id);

            CREATE TABLE IF NOT EXISTS memory_provenance (
                memory_id       TEXT NOT NULL REFERENCES memory(id),
                session_id      TEXT NOT NULL REFERENCES session(id),
                message_idx     INTEGER NOT NULL,
                PRIMARY KEY (memory_id, session_id, message_idx)
            );

            CREATE INDEX IF NOT EXISTS idx_memory_provenance_memory
                ON memory_provenance(memory_id);

            CREATE INDEX IF NOT EXISTS idx_memory_provenance_session
                ON memory_provenance(session_id);

            CREATE TABLE IF NOT EXISTS memory_recall_log (
                memory_id   TEXT NOT NULL REFERENCES memory(id),
                query_hash  TEXT NOT NULL,
                cosine      REAL NOT NULL,
                ts          TEXT NOT NULL,
                PRIMARY KEY (memory_id, query_hash, cosine, ts)
            );

            CREATE INDEX IF NOT EXISTS idx_memory_recall_log_memory
                ON memory_recall_log(memory_id);

            CREATE TABLE IF NOT EXISTS dream_log (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                dream_id         TEXT NOT NULL UNIQUE,
                source_db_path   TEXT NOT NULL,
                output_db_path   TEXT NOT NULL,
                instructions     TEXT,
                status           TEXT NOT NULL,
                error_type       TEXT,
                error_message    TEXT,
                scanned          INTEGER NOT NULL,
                archived         INTEGER NOT NULL,
                merged           INTEGER NOT NULL,
                promoted         INTEGER NOT NULL,
                insights_pending INTEGER NOT NULL,
                elapsed_s        REAL NOT NULL,
                started_at       TEXT NOT NULL,
                ended_at         TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS dream_decision (
                dream_id     TEXT NOT NULL REFERENCES dream_log(dream_id) ON DELETE CASCADE,
                cluster_id   INTEGER NOT NULL,
                decision     TEXT NOT NULL,
                reason       TEXT,
                archived_ids TEXT,
                canonical_id TEXT,
                PRIMARY KEY (dream_id, cluster_id)
            );
            """
        )
        # v1.0 column additions on existing memory table — additive, safe to re-run.
        # Must run outside executescript() because ALTER TABLE cannot be batched
        # inside the same script that may have already committed above.
        existing_cols = {
            r[1] for r in self.conn.execute("PRAGMA table_info(memory)").fetchall()
        }
        for column, ddl in [
            ("kind",        "ALTER TABLE memory ADD COLUMN kind TEXT NOT NULL DEFAULT 'extracted'"),
            ("promoted_at", "ALTER TABLE memory ADD COLUMN promoted_at TEXT"),
            ("importance",  "ALTER TABLE memory ADD COLUMN importance REAL"),
        ]:
            if column not in existing_cols:
                self.conn.execute(ddl)
        self.conn.commit()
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
                    status, version, lineage_id, recall_count, last_recalled_at,
                    kind, promoted_at, importance
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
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
                    memory.kind,
                    memory.promoted_at,
                    memory.importance,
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
            if entities:
                self._link_entities(cur, memory.id, entities)
            self.conn.commit()
        except sqlite3.IntegrityError:
            self.conn.rollback()
            raise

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

    def get_by_hash(self, hash_: str) -> Memory | None:
        """Return the Memory row with this content hash, or None if absent."""
        row = self.conn.execute("SELECT * FROM memory WHERE hash = ? LIMIT 1", (hash_,)).fetchone()
        return _row_to_memory(row) if row else None

    def bump_version(self, memory_id: str) -> None:
        """Increment Memory.version on a dedup-merge. Updates only the version
        column; lineage_id stays the same since this is the same lineage chain.

        Used by ``extract()`` to record that the system has re-encountered
        the same fact — feeds dreaming()'s consolidation score component.
        """
        self.conn.execute(
            "UPDATE memory SET version = version + 1 WHERE id = ?", (memory_id,)
        )
        self.conn.commit()

    def list_active(self) -> list[Memory]:
        """Return all active memory rows (used by dreaming for decay scoring)."""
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
        # v0.3.7 P3: sqlite-vec's KNN syntax requires the WHERE clause on
        # the virtual table to contain ONLY ``embedding MATCH`` and ``k =``;
        # JOIN-based predicates here can be silently ignored. Restructure
        # as a CTE: KNN alone in the CTE, then filter via JOIN outside.
        # We over-fetch (k * 4, capped at 200) inside the KNN to compensate
        # for downstream filtering trimming the result.
        knn_k = min(k * 4, 200)
        clauses = ["m.status = 'active'", "m.kind IN ('extracted', 'summary')"]
        params: list[Any] = [_emb_to_bytes(query_embedding), knn_k]
        if speaker is not None:
            clauses.append("m.speaker = ?")
            params.append(speaker)
        where = " AND ".join(clauses)
        params.append(k)
        sql = (
            "WITH knn AS ("
            "  SELECT id, distance FROM vec_memory "
            "  WHERE embedding MATCH ? AND k = ?"
            ") "
            "SELECT v.id AS id, v.distance AS distance "
            "FROM knn v JOIN memory m ON m.id = v.id "
            f"WHERE {where} "
            "ORDER BY v.distance "
            "LIMIT ?"
        )
        rows = self.conn.execute(sql, tuple(params)).fetchall()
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
        clauses = ["m.status = 'active'", "m.kind IN ('extracted', 'summary')"]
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

    def archive_many(self, ids: list[str]) -> None:
        """Batch-archive ``ids`` in a single transaction.

        Preferred over a loop of ``archive(id)`` calls for large dreamings:
        N commits across N rows is pathological at scale (a 100K-row dreaming
        becomes 100K transactions). This collapses to one commit.
        """
        if not ids:
            return
        self.conn.executemany(
            "UPDATE memory SET status = 'archived' WHERE id = ?",
            [(id_,) for id_ in ids],
        )
        self.conn.commit()

    def entity_counts_for(self, memory_ids: list[str]) -> dict[str, int]:
        """Return ``{memory_id: entity_count}`` for the given IDs.

        Single GROUP BY query keyed on ``memory_id``. Missing keys in the
        result mean the memory has 0 linked entities (the JOIN returns no row
        for them). Empty input returns an empty dict.

        Used by ``dreaming()``'s conceptual component (v0.4.0) — a memory tagged
        with many entities is densely connected to the entity graph and is
        therefore worth preserving even when its other signals are weak.
        """
        if not memory_ids:
            return {}
        placeholders = ",".join("?" * len(memory_ids))
        rows = self.conn.execute(
            f"""
            SELECT memory_id, COUNT(*) AS n
            FROM memory_entity
            WHERE memory_id IN ({placeholders})
            GROUP BY memory_id
            """,
            memory_ids,
        ).fetchall()
        return {r["memory_id"]: int(r["n"]) for r in rows}

    def persist_session(
        self,
        session_id: str,
        messages: list[dict[str, str]],
        session_date: str | None = None,
    ) -> None:
        """Write a session row + its messages to the persistence tier used by
        ``dreaming()``'s REM phase to mine insights.

        Idempotent — passing the same session_id twice is a no-op via
        INSERT OR IGNORE.
        """
        speakers: list[str] = []
        for m in messages:
            speaker = m.get("name") or m.get("speaker")
            if speaker and speaker not in speakers:
                speakers.append(speaker)
        speaker_a = speakers[0] if speakers else None
        speaker_b = speakers[1] if len(speakers) >= 2 else None
        started_at = session_date or datetime.now(UTC).isoformat()

        self.conn.execute(
            "INSERT OR IGNORE INTO session "
            "(id, started_at, speaker_a, speaker_b, extracted_at) "
            "VALUES (?, ?, ?, ?, ?)",
            (
                session_id,
                started_at,
                speaker_a,
                speaker_b,
                datetime.now(UTC).isoformat(),
            ),
        )
        rows = [
            (
                session_id,
                idx,
                m.get("name") or m.get("speaker"),
                m.get("date") or session_date,
                m.get("content") or m.get("text") or "",
            )
            for idx, m in enumerate(messages)
        ]
        self.conn.executemany(
            "INSERT OR IGNORE INTO session_message "
            "(session_id, idx, speaker, date, text) VALUES (?, ?, ?, ?, ?)",
            rows,
        )
        self.conn.commit()

    def link_memory_provenance(
        self, memory_id: str, session_id: str, message_idx: int
    ) -> None:
        """Link a memory back to the session message it was extracted from.
        Idempotent — uses INSERT OR IGNORE."""
        self.conn.execute(
            "INSERT OR IGNORE INTO memory_provenance "
            "(memory_id, session_id, message_idx) VALUES (?, ?, ?)",
            (memory_id, session_id, message_idx),
        )
        self.conn.commit()

    def log_recall_batch(
        self,
        query: str,
        hits: list[tuple[str, float]],
    ) -> None:
        """Log a recall batch: for each (memory_id, cosine) pair, persist
        (memory_id, query_hash, cosine, ts). Feeds dreaming()'s relevance +
        query-diversity score components.

        Note: ``search_hybrid`` returns RRF-fused rank scores (not pure cosine
        distances). These are logged in the ``cosine`` column as a relevance
        proxy — the absolute scale doesn't matter because ``dreaming()``'s
        relevance component clamps the AVG to [0, 1].

        Idempotent on (memory_id, query_hash, ts) PK — re-logging the same
        triple at the same instant is a no-op via INSERT OR IGNORE.
        """
        import hashlib
        from datetime import UTC, datetime

        if not hits:
            return
        query_norm = " ".join(query.lower().split())
        qh = hashlib.sha1(query_norm.encode("utf-8")).hexdigest()
        ts = datetime.now(UTC).isoformat()
        rows = [(mid, qh, float(cos), ts) for (mid, cos) in hits]
        self.conn.executemany(
            "INSERT OR IGNORE INTO memory_recall_log "
            "(memory_id, query_hash, cosine, ts) VALUES (?, ?, ?, ?)",
            rows,
        )
        self.conn.commit()

    def recall_signals_for(
        self, memory_ids: list[str]
    ) -> dict[str, RecallSignals]:
        """Return aggregated recall signals for the given memories. Memories
        with no log rows are returned as RecallSignals(0.0, 0, 0).
        """
        if not memory_ids:
            return {}
        placeholders = ",".join("?" * len(memory_ids))
        rows = self.conn.execute(
            f"""
            SELECT memory_id,
                   AVG(cosine) AS avg_cos,
                   COUNT(DISTINCT query_hash) AS distinct_q,
                   COUNT(*) AS total
            FROM memory_recall_log
            WHERE memory_id IN ({placeholders})
            GROUP BY memory_id
            """,
            memory_ids,
        ).fetchall()
        result: dict[str, RecallSignals] = {
            r[0]: RecallSignals(
                avg_cosine=float(r[1] or 0.0),
                distinct_queries=int(r[2] or 0),
                total_hits=int(r[3] or 0),
            )
            for r in rows
        }
        for mid in memory_ids:
            result.setdefault(mid, RecallSignals(0.0, 0, 0))
        return result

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

    # ------------------------------------------------------------------
    # Phase 1/6 helpers (dreaming v1.0 orchestrator)
    # ------------------------------------------------------------------

    def _row_to_memory(self, row: sqlite3.Row) -> Memory:
        """Instance-method wrapper around the module-level ``_row_to_memory``
        so callers can always use ``self._row_to_memory(r)`` regardless of
        whether they have access to the module namespace.
        """
        return _row_to_memory(row)

    def promote_many(self, ids: list[str], promoted_at: str | None = None) -> None:
        """Stamp ``promoted_at`` on the given memories. Default = now()."""
        if not ids:
            return
        ts = promoted_at or datetime.now(UTC).isoformat()
        self.conn.executemany(
            "UPDATE memory SET promoted_at = ? WHERE id = ?",
            [(ts, i) for i in ids],
        )
        self.conn.commit()

    def delete_orphan_entity_links(self, archived_ids: list[str]) -> None:
        """Remove memory_entity rows for archived memories.

        Recall already filters status='active' so these were dead weight;
        this method makes the cleanup explicit so the entity graph stays
        sized to live data.
        """
        if not archived_ids:
            return
        placeholders = ",".join("?" * len(archived_ids))
        self.conn.execute(
            f"DELETE FROM memory_entity WHERE memory_id IN ({placeholders})",
            archived_ids,
        )
        self.conn.commit()

    def list_active_extracted(self) -> list[Memory]:
        """Return active memories that are recall-eligible: kind in
        ('extracted', 'summary'). Excludes kind='insight' (pending) and
        'narrative' (diary-only).
        """
        rows = self.conn.execute(
            "SELECT * FROM memory "
            "WHERE status = 'active' AND kind IN ('extracted', 'summary')"
        ).fetchall()
        return [self._row_to_memory(r) for r in rows]

    def load_messages_for_session(self, session_id: str) -> list[dict[str, str]]:
        """Load all messages for a session, in idx order."""
        rows = self.conn.execute(
            "SELECT idx, speaker, date, text FROM session_message "
            "WHERE session_id = ? ORDER BY idx",
            (session_id,),
        ).fetchall()
        return [
            {
                "idx": r[0],
                "speaker": r[1] or "",
                "date": r[2] or "",
                "text": r[3],
            }
            for r in rows
        ]

    def list_sessions_linked_to_memories(
        self, memory_ids: list[str]
    ) -> list[str]:
        """Distinct session IDs referenced by these memories' provenance."""
        if not memory_ids:
            return []
        placeholders = ",".join("?" * len(memory_ids))
        rows = self.conn.execute(
            f"SELECT DISTINCT session_id FROM memory_provenance "
            f"WHERE memory_id IN ({placeholders})",
            memory_ids,
        ).fetchall()
        return [r[0] for r in rows]

    def append_dream_log(self, **fields: object) -> None:
        """Insert one row into dream_log. Caller passes named fields."""
        cols = list(fields.keys())
        vals = [fields[c] for c in cols]
        placeholders = ",".join("?" * len(cols))
        self.conn.execute(
            f"INSERT INTO dream_log ({','.join(cols)}) VALUES ({placeholders})",
            vals,
        )
        self.conn.commit()

    def append_dream_decision(
        self,
        dream_id: str,
        cluster_id: int,
        decision: str,
        reason: str | None,
        archived_ids: list[str] | None,
        canonical_id: str | None,
    ) -> None:
        """Insert one dream_decision row."""
        import json

        self.conn.execute(
            "INSERT INTO dream_decision "
            "(dream_id, cluster_id, decision, reason, archived_ids, canonical_id) "
            "VALUES (?, ?, ?, ?, ?, ?)",
            (
                dream_id,
                cluster_id,
                decision,
                reason,
                json.dumps(archived_ids or []),
                canonical_id,
            ),
        )
        self.conn.commit()
