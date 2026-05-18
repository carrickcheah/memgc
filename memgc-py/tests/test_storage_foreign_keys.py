"""I8 regression: PRAGMA foreign_keys must be ON on every Storage connection."""

from __future__ import annotations

import sqlite3
from pathlib import Path

import pytest

from memgc.storage import Storage


def test_foreign_keys_pragma_is_on(tmp_path: Path) -> None:
    storage = Storage(tmp_path / "fk.db")
    result = storage.conn.execute("PRAGMA foreign_keys").fetchone()
    assert result[0] == 1, (
        f"I8 regression: PRAGMA foreign_keys should be 1 (ON), got {result[0]}"
    )


def test_foreign_key_constraint_fires_on_dream_decision(tmp_path: Path) -> None:
    """Inserting a dream_decision with a non-existent dream_id must raise.

    (Schema declares dream_decision.dream_id REFERENCES dream_log(dream_id).
    With FK enforcement OFF, this insert succeeds silently. With it ON,
    SQLite raises sqlite3.IntegrityError on commit.)
    """
    storage = Storage(tmp_path / "fk2.db")
    with pytest.raises(sqlite3.IntegrityError, match="FOREIGN KEY"):
        storage.append_dream_decision(
            dream_id="nonexistent_dream_xyz",
            cluster_id=0,
            decision="ARCHIVE",
            reason="test",
            archived_ids=[],
            canonical_id=None,
        )
