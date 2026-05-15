"""DeepSeek chat-completion client (OpenAI-compatible API).

Uses ``api.deepseek.com`` as an OpenAI-compatible base URL. Both
``deepseek-v4-flash`` and ``deepseek-v4-pro`` are supported.

For the PRISM pipeline this is a drop-in replacement for
:class:`AzureOpenAIClient`. Pass it via ``MemGC.open(..., llm=DeepSeekClient.from_env())``.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Any

from dotenv import load_dotenv
from openai import OpenAI

from .base import ChatMessage, ChatResponse, StreamCallback

DEFAULT_ENV_PATH = Path(__file__).resolve().parents[3].parent / ".env"


class DeepSeekClient:
    """DeepSeek deployment, configured for chat completions via OpenAI SDK."""

    def __init__(
        self,
        *,
        api_key: str,
        model: str = "deepseek-v4-flash",
        base_url: str = "https://api.deepseek.com",
        timeout_s: float = 180.0,
        max_retries: int = 1,
    ) -> None:
        self._client = OpenAI(
            api_key=api_key,
            base_url=base_url,
            timeout=timeout_s,
            max_retries=max_retries,
        )
        self._model = model

    @classmethod
    def from_env(cls, env_path: Path | str | None = None) -> DeepSeekClient:
        path = Path(env_path) if env_path else DEFAULT_ENV_PATH
        if path.exists():
            load_dotenv(path, override=False)
        api_key = os.environ["DEEPSEEK_API_KEY"]
        model = os.environ.get("DEEPSEEK_MODEL", "deepseek-v4-flash")
        base_url = os.environ.get("DEEPSEEK_BASE_URL", "https://api.deepseek.com")
        return cls(api_key=api_key, model=model, base_url=base_url)

    def chat(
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
            kwargs["max_tokens"] = max_tokens
        if response_format is not None:
            kwargs["response_format"] = response_format
        # DeepSeek v4 defaults to thinking mode (chain-of-thought before
        # final answer). PRISM already does its own multi-step reasoning;
        # adding hidden thinking ~4x's output tokens for no measurable
        # accuracy gain on the bench. Disable via extra_body. Override
        # with env MEMGC_DEEPSEEK_THINKING=enabled if you want it on.
        thinking_mode = os.environ.get("MEMGC_DEEPSEEK_THINKING", "disabled").lower()
        if thinking_mode in {"disabled", "off", "false", "0", "no"}:
            kwargs["extra_body"] = {"thinking": {"type": "disabled"}}
        elif thinking_mode in {"enabled", "on", "true", "1", "yes"}:
            kwargs["extra_body"] = {"thinking": {"type": "enabled"}}

        if stream_cb is not None:
            kwargs["stream"] = True
            kwargs["stream_options"] = {"include_usage": True}
            content_parts: list[str] = []
            prompt_tokens = 0
            completion_tokens = 0
            for chunk in self._client.chat.completions.create(**kwargs):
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
                    "WARN: DeepSeek streaming returned no usage chunk; "
                    "token counts will read 0",
                    file=sys.stderr,
                )
            return ChatResponse(
                content="".join(content_parts),
                input_tokens=prompt_tokens,
                output_tokens=completion_tokens,
            )

        response = self._client.chat.completions.create(**kwargs)
        choice = response.choices[0]
        usage = response.usage
        if usage is None:
            print(
                "WARN: DeepSeek response had no usage; token counts read 0",
                file=sys.stderr,
            )
        return ChatResponse(
            content=choice.message.content or "",
            input_tokens=usage.prompt_tokens if usage else 0,
            output_tokens=usage.completion_tokens if usage else 0,
        )
