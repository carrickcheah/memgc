"""Ollama local-LLM client.

Talks to a running ``ollama serve`` daemon (default ``http://localhost:11434``).
Uses the official ``ollama`` Python SDK, which is OpenAI-style under the hood
but talks to llama.cpp via Metal-tuned kernels on Apple Silicon — typically
2-3x faster than vanilla HF transformers for LLM decode on M-series.

Intended for memgc's "cheap stage" routing — small models (e.g.
``hf.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF``) on Analyzer + Verifier while
the Generator stays on a stronger cloud LLM.

Drop-in for :class:`AzureOpenAIClient`. Pass via
``MemGC.open(..., analyzer_llm=OllamaClient.from_env(), verifier_llm=...)``.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Any

from dotenv import load_dotenv
from ollama import Client

from .base import ChatMessage, ChatResponse, StreamCallback

DEFAULT_ENV_PATH = Path(__file__).resolve().parents[3].parent / ".env"
DEFAULT_MODEL = "hf.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF"
DEFAULT_HOST = "http://localhost:11434"


class OllamaClient:
    """Local Ollama deployment, configured for chat completions."""

    def __init__(
        self,
        *,
        model: str = DEFAULT_MODEL,
        host: str = DEFAULT_HOST,
        timeout_s: float = 180.0,
    ) -> None:
        self._client = Client(host=host, timeout=timeout_s)
        self._model = model

    @classmethod
    def from_env(cls, env_path: Path | str | None = None) -> OllamaClient:
        path = Path(env_path) if env_path else DEFAULT_ENV_PATH
        if path.exists():
            load_dotenv(path, override=False)
        model = os.environ.get("OLLAMA_MODEL", DEFAULT_MODEL)
        host = os.environ.get("OLLAMA_HOST", DEFAULT_HOST)
        return cls(model=model, host=host)

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: StreamCallback | None = None,
    ) -> ChatResponse:
        options: dict[str, Any] = {"temperature": temperature}
        if max_tokens is not None:
            options["num_predict"] = max_tokens

        # Ollama's JSON-mode flag is `format="json"`; OpenAI-style
        # ``response_format={"type":"json_object"}`` does not work.
        fmt: Any = None
        if response_format is not None:
            if response_format.get("type") == "json_object":
                fmt = "json"

        api_messages = [{"role": m.role, "content": m.content} for m in messages]

        if stream_cb is not None:
            content_parts: list[str] = []
            prompt_tokens = 0
            completion_tokens = 0
            for chunk in self._client.chat(
                model=self._model,
                messages=api_messages,
                stream=True,
                options=options,
                format=fmt,
            ):
                delta = chunk.message.content if chunk.message else None
                if delta:
                    content_parts.append(delta)
                    stream_cb(delta)
                if chunk.done:
                    prompt_tokens = int(getattr(chunk, "prompt_eval_count", 0) or 0)
                    completion_tokens = int(getattr(chunk, "eval_count", 0) or 0)
            if prompt_tokens == 0 and content_parts:
                print(
                    "WARN: Ollama streaming returned no usage counts; "
                    "token counts will read 0",
                    file=sys.stderr,
                )
            return ChatResponse(
                content="".join(content_parts),
                input_tokens=prompt_tokens,
                output_tokens=completion_tokens,
            )

        response = self._client.chat(
            model=self._model,
            messages=api_messages,
            stream=False,
            options=options,
            format=fmt,
        )
        msg = response.message
        content = msg.content if msg else ""
        return ChatResponse(
            content=content or "",
            input_tokens=int(getattr(response, "prompt_eval_count", 0) or 0),
            output_tokens=int(getattr(response, "eval_count", 0) or 0),
        )
