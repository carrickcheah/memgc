from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any
from uuid import uuid4


@dataclass
class Memory:
    id: str
    scope: str
    content: str
    created_at: datetime
    importance: float = 0.5
    tags: list[str] = field(default_factory=list)
    last_accessed: datetime | None = None
    ttl_seconds: int | None = None
    metadata: dict[str, Any] = field(default_factory=dict)
    embedding: list[float] | None = None

    @classmethod
    def new(
        cls,
        scope: str,
        content: str,
        *,
        importance: float = 0.5,
        tags: list[str] | None = None,
        ttl_seconds: int | None = None,
        metadata: dict[str, Any] | None = None,
        embedding: list[float] | None = None,
    ) -> Memory:
        return cls(
            id=str(uuid4()),
            scope=scope,
            content=content,
            created_at=datetime.now(timezone.utc),
            importance=importance,
            tags=list(tags) if tags else [],
            ttl_seconds=ttl_seconds,
            metadata=dict(metadata) if metadata else {},
            embedding=list(embedding) if embedding else None,
        )


@dataclass
class Query:
    scope: str
    limit: int = 10
    offset: int = 0
    tags: list[str] = field(default_factory=list)
    text: str | None = None
    vector: list[float] | None = None
