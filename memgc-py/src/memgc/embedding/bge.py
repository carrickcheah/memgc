"""Local BGE-M3 embedder via sentence-transformers.

Default embedder for memgc since Fix #8. Uses ``BAAI/bge-m3`` (568M params,
~2.3GB cached at ``~/.cache/huggingface/``) running locally — no API call
per embed, no per-1M-tokens cost. Multilingual (100+ languages),
top-tier on MTEB benchmarks.

Output: 1024-dim dense vectors (the model also supports sparse and
multi-vector retrieval; we use only the dense head here for compatibility
with sqlite-vec's fixed-dim vector column).

For Azure / OpenAI ``text-embedding-3-large`` (3072-d, paid API), use the
``Embedder`` class in ``memgc/embedding/openai.py`` and pass it explicitly
to ``MemGC.open(embedder=...)``.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ..schema import EMBEDDING_DIM

if TYPE_CHECKING:
    from sentence_transformers import SentenceTransformer

DEFAULT_MODEL = "BAAI/bge-m3"


class BgeEmbedder:
    """Local sentence-transformers embedder; lazy-loads the model on first use.

    Same public interface as ``embedding.openai.Embedder``:
        - ``embed(texts: list[str]) -> list[list[float]]``
        - ``embed_one(text: str) -> list[float]``

    The model loads on first ``embed()`` call (~5s on M-series silicon).
    Subsequent calls reuse the loaded model.
    """

    def __init__(self, model_name: str = DEFAULT_MODEL) -> None:
        self._model_name = model_name
        self._model: SentenceTransformer | None = None

    def _ensure_model(self) -> SentenceTransformer:
        if self._model is None:
            try:
                from sentence_transformers import SentenceTransformer
            except ImportError as e:
                raise ImportError(
                    "BgeEmbedder requires sentence-transformers. "
                    "Install the local profile:\n"
                    "    uv add 'memgc[local]'\n"
                    "Or inject a custom Embedder via MemGC.open(embedder=...)."
                ) from e

            self._model = SentenceTransformer(self._model_name)
        return self._model

    def embed(self, texts: list[str]) -> list[list[float]]:
        if not texts:
            return []
        model = self._ensure_model()
        # SentenceTransformer.encode returns numpy ndarray; convert to plain
        # Python lists so the output type matches the API of the OpenAI
        # Embedder class (callers pass through to sqlite-vec which wants list).
        embeddings = model.encode(texts, normalize_embeddings=True, show_progress_bar=False)
        result: list[list[float]] = [emb.tolist() for emb in embeddings]
        for emb in result:
            if len(emb) != EMBEDDING_DIM:
                raise ValueError(
                    f"BgeEmbedder produced {len(emb)}-dim vector but "
                    f"schema.EMBEDDING_DIM is {EMBEDDING_DIM}. Update "
                    f"EMBEDDING_DIM or pick a model whose dim matches."
                )
        return result

    def embed_one(self, text: str) -> list[float]:
        if not text:
            return [0.0] * EMBEDDING_DIM
        return self.embed([text])[0]
