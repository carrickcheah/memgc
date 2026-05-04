from __future__ import annotations

from typing import Callable

import pytest

from agentgc.storage.base import Storage
from agentgc.storage.memory import InMemoryStorage

# Each entry is a zero-arg factory producing a fresh Storage instance.
# Add new adapters here and the contract suite runs against them automatically.
STORAGE_FACTORIES: list[Callable[[], Storage]] = [
    InMemoryStorage,
    # SqliteStorage,    # Day 2
    # PostgresStorage,  # Day 2
]


@pytest.fixture(params=STORAGE_FACTORIES, ids=lambda f: f.__name__)
def storage(request) -> Storage:
    return request.param()
