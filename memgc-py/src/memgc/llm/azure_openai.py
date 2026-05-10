"""Azure OpenAI chat-completion client.

URL pattern (handled by openai SDK):
    {azure_endpoint}/openai/deployments/{deployment}/chat/completions?api-version={ver}

For gpt-5+ / o-series we pass ``max_completion_tokens`` (older naming
``max_tokens`` is rejected by these models).
"""

from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Any

from dotenv import load_dotenv
from openai import AzureOpenAI

from .base import ChatMessage, ChatResponse, StreamCallback

DEFAULT_ENV_PATH = Path(__file__).resolve().parents[3].parent / ".env"


class AzureOpenAIClient:
    """Azure OpenAI deployment, configured for chat completions."""

    def __init__(
        self,
        *,
        api_key: str,
        api_version: str,
        azure_endpoint: str,
        deployment: str,
        timeout_s: float = 90.0,
        max_retries: int = 1,
    ) -> None:
        self._client = AzureOpenAI(
            api_key=api_key,
            api_version=api_version,
            azure_endpoint=azure_endpoint,
            timeout=timeout_s,
            max_retries=max_retries,
        )
        self._deployment = deployment

    @classmethod
    def from_env(cls, env_path: Path | str | None = None) -> AzureOpenAIClient:
        path = Path(env_path) if env_path else DEFAULT_ENV_PATH
        if path.exists():
            load_dotenv(path, override=False)

        api_key = os.environ["AZURE_OPENAI_API_KEY"]
        endpoint = os.environ.get("AZURE_OPENAI_BASE_URL") or os.environ["AZURE_OPENAI_ENDPOINT"]
        api_version = os.environ.get("AZURE_OPENAI_API_VERSION", "2025-04-01-preview")
        deployment = (
            os.environ.get("AZURE_OPENAI_DEPLOYMENT")
            or os.environ.get("AZURE_OPENAI_MODEL", "gpt-5.5")
        )
        return cls(
            api_key=api_key,
            api_version=api_version,
            azure_endpoint=endpoint,
            deployment=deployment,
        )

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
            "model": self._deployment,
            "messages": [{"role": m.role, "content": m.content} for m in messages],
        }
        # v0.3.7 P4: gpt-5+ / o-series reject `temperature != 1` and use
        # `max_completion_tokens`; older models (gpt-4o etc.) reject
        # `max_completion_tokens` and use `max_tokens`. Gate BOTH on
        # _is_reasoning_model — previously max_completion_tokens was sent
        # unconditionally, which 400'd on non-reasoning deployments.
        is_reasoning = self._is_reasoning_model()
        if not is_reasoning:
            kwargs["temperature"] = temperature
        if max_tokens is not None:
            if is_reasoning:
                kwargs["max_completion_tokens"] = max_tokens
            else:
                kwargs["max_tokens"] = max_tokens
        if response_format is not None:
            kwargs["response_format"] = response_format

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
            # v0.3.7 P4: warn loudly if Azure didn't honor include_usage
            # (some pre-2024-12 API versions silently omit the usage chunk).
            # Bench operators need to know the per-Q token total is wrong.
            if prompt_tokens == 0 and content_parts:
                print(
                    "WARN: Azure streaming returned no usage chunk; "
                    "token counts will read 0 (check stream_options support)",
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
                "WARN: Azure response had no usage; token counts read 0",
                file=sys.stderr,
            )
        return ChatResponse(
            content=choice.message.content or "",
            input_tokens=usage.prompt_tokens if usage else 0,
            output_tokens=usage.completion_tokens if usage else 0,
        )

    def _is_reasoning_model(self) -> bool:
        # v0.3.7 P4: explicit env override takes precedence — Azure deployment
        # names are arbitrary strings (e.g. "prod-reasoning") that won't
        # match a prefix check. Set MEMGC_REASONING_MODEL=true / false to
        # force the gate; otherwise fall back to model-name prefix match.
        override = os.environ.get("MEMGC_REASONING_MODEL", "").strip().lower()
        if override in {"true", "1", "yes"}:
            return True
        if override in {"false", "0", "no"}:
            return False
        name = self._deployment.lower()
        return name.startswith(("gpt-5", "gpt-6", "o1", "o2", "o3", "o4", "o5", "o6"))
