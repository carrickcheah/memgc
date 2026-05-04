from __future__ import annotations

from abc import ABC, abstractmethod

from agentgc.memory import Memory, Query


class Storage(ABC):
    """Storage contract every adapter must satisfy.

    Same-id semantics for save: upsert (replace existing). Adapters that need
    different semantics (e.g. raise on conflict) can override save and document it.
    """

    @abstractmethod
    async def save(self, memory: Memory) -> None: ...

    @abstractmethod
    async def query(self, query: Query) -> list[Memory]: ...

    @abstractmethod
    async def delete(self, id: str) -> None: ...

    async def batch_save(self, memories: list[Memory]) -> None:
        for m in memories:
            await self.save(m)

    async def batch_delete(self, ids: list[str]) -> None:
        for i in ids:
            await self.delete(i)
