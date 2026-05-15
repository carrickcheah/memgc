"""Cerebras Cloud chat-completion client.

Cerebras runs open-weights models on wafer-scale silicon at ~2000 tok/s —
roughly 20-40x faster than typical Nvidia GPU inference. Default model is
``qwen-3-235b-a22b-instruct-2507`` (Qwen3 235B/22B-active, instruct variant,
no chain-of-thought) which suits PRISM well because PRISM already does its
own multi-step reasoning.

Drop-in replacement for :class:`AzureOpenAIClient`. Pass via
``MemGC.open(..., llm=CerebrasClient.from_env())``.
"""

from __future__ import annotations

import os
import sys
import threading
from pathlib import Path
from typing import Any

from cerebras.cloud.sdk import Cerebras
from dotenv import load_dotenv

from .base import ChatMessage, ChatResponse, StreamCallback

DEFAULT_ENV_PATH = Path(__file__).resolve().parents[3].parent / ".env"


class CerebrasClient:
    """Cerebras Cloud deployment, configured for chat completions."""

    def __init__(
        self,
        *,
        api_key: str,
        model: str = "qwen-3-235b-a22b-instruct-2507",
        timeout_s: float = 180.0,
        max_retries: int = 8,
        max_concurrent: int | None = None,
    ) -> None:
        # Cerebras free/low tiers throttle aggressively on burst (PRISM
        # generator runs N=7 in parallel). Default to 8 retries with the
        # SDK's built-in exponential backoff so bursty bench runs survive.
        self._client = Cerebras(
            api_key=api_key,
            timeout=timeout_s,
            max_retries=max_retries,
        )
        self._model = model
        # Tier-protective: cap concurrent in-flight requests inside the
        # process. PRISM's N=7 parallel Generator otherwise floods the
        # Cerebras request queue (`queue_exceeded` 429s). Override via
        # MEMGC_CEREBRAS_CONCURRENCY env var. Set to 0 / negative to disable.
        if max_concurrent is None:
            try:
                max_concurrent = int(os.environ.get("MEMGC_CEREBRAS_CONCURRENCY", "2"))
            except ValueError:
                max_concurrent = 2
        self._sem: threading.Semaphore | None = (
            threading.Semaphore(max_concurrent) if max_concurrent > 0 else None
        )

    @classmethod
    def from_env(cls, env_path: Path | str | None = None) -> CerebrasClient:
        path = Path(env_path) if env_path else DEFAULT_ENV_PATH
        if path.exists():
            load_dotenv(path, override=False)
        api_key = os.environ["CEREBRAS_API_KEY"]
        model = os.environ.get("CEREBRAS_MODEL", "qwen-3-235b-a22b-instruct-2507")
        return cls(api_key=api_key, model=model)

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: StreamCallback | None = None,
    ) -> ChatResponse:
        if self._sem is not None:
            with self._sem:
                return self._chat_impl(
                    messages,
                    temperature=temperature,
                    max_tokens=max_tokens,
                    response_format=response_format,
                    stream_cb=stream_cb,
                )
        return self._chat_impl(
            messages,
            temperature=temperature,
            max_tokens=max_tokens,
            response_format=response_format,
            stream_cb=stream_cb,
        )

    def _chat_impl(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: StreamCallback | None = None,
    ) -> ChatResponse:
        kwargs: dict[str, Any] = {
            "model": self._model,
            "messages": [{"role": m.role, "content": m.content} for m in messages],
            "temperature": temperature,
        }
        if max_tokens is not None:
            kwargs["max_completion_tokens"] = max_tokens
        if response_format is not None:
            kwargs["response_format"] = response_format

        if stream_cb is not None:
            kwargs["stream"] = True
            kwargs["stream_options"] = {"include_usage": True}
            content_parts: list[str] = []
            prompt_tokens = 0
            completion_tokens = 0
            stream: Any = self._client.chat.completions.create(**kwargs)
            for chunk in stream:
                if chunk.choices:
                    delta = chunk.choices[0].delta
                    if delta and delta.content:
                        content_parts.append(delta.content)
                        stream_cb(delta.content)
                usage = getattr(chunk, "usage", None)
                if usage is not None:
                    prompt_tokens = usage.prompt_tokens
                    completion_tokens = usage.completion_tokens
            if prompt_tokens == 0 and content_parts:
                print(
                    "WARN: Cerebras streaming returned no usage chunk; "
                    "token counts will read 0",
                    file=sys.stderr,
                )
            return ChatResponse(
                content="".join(content_parts),
                input_tokens=prompt_tokens,
                output_tokens=completion_tokens,
            )

        response: Any = self._client.chat.completions.create(**kwargs)
        choice = response.choices[0]
        usage = response.usage
        if usage is None:
            print(
                "WARN: Cerebras response had no usage; token counts read 0",
                file=sys.stderr,
            )
        return ChatResponse(
            content=choice.message.content or "",
            input_tokens=usage.prompt_tokens if usage else 0,
            output_tokens=usage.completion_tokens if usage else 0,
        )
