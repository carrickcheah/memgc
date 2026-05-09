"""LLM client Protocol and message/response types.

memgc is BYO-LLM: callers pass their own client. Any object satisfying
``LlmClient`` works (including mocks for tests).
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Any, Literal, Protocol, runtime_checkable


@dataclass(frozen=True)
class ChatMessage:
    role: Literal["system", "user", "assistant"]
    content: str


@dataclass(frozen=True)
class ChatResponse:
    content: str
    input_tokens: int
    output_tokens: int


StreamCallback = Callable[[str], None]


@runtime_checkable
class LlmClient(Protocol):
    """Minimal chat-completion interface.

    If ``stream_cb`` is set, the client streams server tokens and invokes
    the callback once per delta. The final ``ChatResponse`` still holds
    the full content and usage counts.
    """

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: StreamCallback | None = None,
    ) -> ChatResponse: ...
