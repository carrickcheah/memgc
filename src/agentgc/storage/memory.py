from __future__ import annotations

from agentgc.memory import Memory, Query
from agentgc.storage.base import Storage


class InMemoryStorage(Storage):
    """In-process dict-backed storage. For tests and quick demos only."""

    def __init__(self) -> None:
        self._memories: dict[str, Memory] = {}

    async def save(self, memory: Memory) -> None:
        self._memories[memory.id] = memory

    async def query(self, query: Query) -> list[Memory]:
        results = [m for m in self._memories.values() if m.scope == query.scope]

        if query.tags:
            wanted = set(query.tags)
            results = [m for m in results if wanted.intersection(m.tags)]

        if query.text:
            needle = query.text.lower()
            results = [m for m in results if needle in m.content.lower()]

        results.sort(key=lambda m: (m.importance, m.created_at), reverse=True)
        return results[query.offset : query.offset + query.limit]

    async def delete(self, id: str) -> None:
        self._memories.pop(id, None)
