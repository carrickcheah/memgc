"""Azure / OpenAI embedding client.

Reads from ``.env`` at the repo root. Auto-detects Azure (when
``AZURE_EMBEDDING_BASE_URL`` is set) and falls back to OpenAI.

Default model: ``text-embedding-3-large`` (3072 dimensions).
"""

from __future__ import annotations

import os
from pathlib import Path

from dotenv import load_dotenv
from openai import AzureOpenAI, OpenAI

from ..schema import EMBEDDING_DIM

DEFAULT_ENV_PATH = Path(__file__).resolve().parents[3].parent / ".env"


class Embedder:
    """Azure-or-OpenAI embedder. Returns 3072-dim float lists."""

    def __init__(
        self,
        client: AzureOpenAI | OpenAI,
        model: str,
    ) -> None:
        self._client = client
        self._model = model

    @classmethod
    def from_env(
        cls,
        env_path: Path | str | None = None,
        *,
        max_retries: int = 3,
    ) -> Embedder:
        # max_retries: bulk extract() ingests can hammer Azure rate limits;
        # the OpenAI SDK default (2) is too low for steady ingestion. Pass
        # an explicit value so 429s are retried with exponential backoff
        # instead of surfacing as raw exceptions to the caller.
        path = Path(env_path) if env_path else DEFAULT_ENV_PATH
        if path.exists():
            load_dotenv(path, override=False)

        model = os.environ.get("OPENAI_EMBEDDING_MODEL", "text-embedding-3-large")
        azure_base = os.environ.get("AZURE_EMBEDDING_BASE_URL")
        if azure_base:
            api_key = os.environ["AZURE_OPENAI_API_KEY"]
            api_version = os.environ.get("AZURE_EMBEDDING_API_VERSION", "2023-05-15")
            client: AzureOpenAI | OpenAI = AzureOpenAI(
                api_key=api_key,
                api_version=api_version,
                azure_endpoint=azure_base,
                max_retries=max_retries,
            )
        else:
            client = OpenAI(
                api_key=os.environ["OPENAI_API_KEY"],
                max_retries=max_retries,
            )

        return cls(client=client, model=model)

    # v0.3.7 P4: text-embedding-3-large hard-caps at 2048 inputs per request
    # AND has a per-batch token-count ceiling. Use a conservative chunk
    # size so large ingests don't 400 partway through.
    _BATCH_LIMIT = 512

    def embed(self, texts: list[str]) -> list[list[float]]:
        if not texts:
            return []
        embeddings: list[list[float]] = []
        for start in range(0, len(texts), self._BATCH_LIMIT):
            batch = texts[start : start + self._BATCH_LIMIT]
            response = self._client.embeddings.create(model=self._model, input=batch)
            batch_embeddings = [d.embedding for d in response.data]
            if len(batch_embeddings) != len(batch):
                raise ValueError(
                    f"Embedder returned {len(batch_embeddings)} embeddings "
                    f"for {len(batch)} inputs (model={self._model})"
                )
            for emb in batch_embeddings:
                if len(emb) != EMBEDDING_DIM:
                    raise ValueError(
                        f"Expected {EMBEDDING_DIM}-dim embedding, got {len(emb)} "
                        f"(model={self._model}). Update EMBEDDING_DIM or change model."
                    )
            embeddings.extend(batch_embeddings)
        return embeddings

    def embed_one(self, text: str) -> list[float]:
        # v0.3.7 P4: empty input silently 400s on some Azure deployments.
        # Return zero vector so callers don't crash on empty queries.
        if not text:
            return [0.0] * EMBEDDING_DIM
        return self.embed([text])[0]
