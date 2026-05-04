from __future__ import annotations

from agentgc.memory import Memory, Query


async def test_save_and_query(storage):
    m = Memory.new(scope="user:alice", content="loves blue")
    await storage.save(m)

    results = await storage.query(Query(scope="user:alice"))

    assert len(results) == 1
    assert results[0].id == m.id
    assert results[0].content == "loves blue"


async def test_scope_isolation(storage):
    await storage.save(Memory.new(scope="user:alice", content="alice secret"))
    await storage.save(Memory.new(scope="user:bob", content="bob secret"))

    alice = await storage.query(Query(scope="user:alice"))
    bob = await storage.query(Query(scope="user:bob"))

    assert len(alice) == 1 and alice[0].content == "alice secret"
    assert len(bob) == 1 and bob[0].content == "bob secret"


async def test_tag_filter(storage):
    await storage.save(Memory.new(scope="u", content="a", tags=["color"]))
    await storage.save(Memory.new(scope="u", content="b", tags=["food"]))
    await storage.save(Memory.new(scope="u", content="c", tags=["color", "food"]))

    color = await storage.query(Query(scope="u", tags=["color"]))

    assert {m.content for m in color} == {"a", "c"}


async def test_keyword_search(storage):
    await storage.save(Memory.new(scope="u", content="loves blue cars"))
    await storage.save(Memory.new(scope="u", content="hates green pasta"))

    blue = await storage.query(Query(scope="u", text="blue"))

    assert len(blue) == 1
    assert "blue" in blue[0].content


async def test_delete(storage):
    m = Memory.new(scope="u", content="x")
    await storage.save(m)

    await storage.delete(m.id)

    assert await storage.query(Query(scope="u")) == []


async def test_pagination(storage):
    for i in range(5):
        await storage.save(Memory.new(scope="u", content=f"m{i}", importance=i / 10))

    page1 = await storage.query(Query(scope="u", limit=2, offset=0))
    page2 = await storage.query(Query(scope="u", limit=2, offset=2))

    assert len(page1) == 2
    assert len(page2) == 2
    assert {m.id for m in page1}.isdisjoint({m.id for m in page2})


async def test_save_is_upsert(storage):
    m = Memory.new(scope="u", content="original")
    await storage.save(m)

    updated = Memory(
        id=m.id,
        scope=m.scope,
        content="updated",
        created_at=m.created_at,
    )
    await storage.save(updated)

    results = await storage.query(Query(scope="u"))
    assert len(results) == 1
    assert results[0].content == "updated"


async def test_batch_save(storage):
    memories = [Memory.new(scope="u", content=f"m{i}") for i in range(3)]

    await storage.batch_save(memories)

    results = await storage.query(Query(scope="u", limit=10))
    assert len(results) == 3


async def test_empty_query_returns_empty(storage):
    results = await storage.query(Query(scope="nobody"))
    assert results == []
