# Q9 — Embedder trait: sync or async, single or batch?

**Status:** ✅ Locked 2026-05-04 — **async + batch.**
**Context:** [`docs/plans/M8b-M9-LongMemEval-LocalUI.md`](../plans/M8b-M9-LongMemEval-LocalUI.md) §M8b-B — Embedder trait + 3 pre-built impls.

---

## The question, in plain English

M8b adds vector retrieval. Embeddings come from an HTTP API (OpenAI, Voyage, Azure OpenAI, Cohere, custom self-hosted). AgentGC needs an `Embedder` trait so callers can BYO embedder the same way they BYO LLM.

Two trait-shape questions:

| Axis | Options |
|---|---|
| **Async / sync** | `fn embed(...) -> Vec<f32>` blocking, or `async fn embed(...) -> Vec<f32>`? |
| **Single / batch** | `fn embed(text: &str) -> Vec<f32>` (one call per text), or `fn embed(texts: Vec<String>) -> Vec<Vec<f32>>` (batch one HTTP call)? |

---

## Why we picked async + batch

### Async — matches `LlmClient::complete`

The existing `LlmClient` trait is async:

```rust
pub trait LlmClient: Send + Sync {
    fn complete(&self, request: CompletionRequest)
        -> impl Future<Output = Result<CompletionResponse, LlmError>> + Send;
}
```

The reasons that drove async there apply identically here: every embedder is HTTP-bound, every caller is a tokio runtime, blocking the async runtime is unacceptable. Mirror the `LlmClient` shape for symmetry. A sync `Embedder` would force callers to `tokio::task::spawn_blocking` around it, which defeats the point.

### Batch — amortizes per-call HTTP cost

OpenAI / Voyage / Cohere / Azure all accept batch requests. A single HTTP roundtrip with 50 texts is **~5-15× faster than 50 sequential calls** because:
- One TLS handshake amortized across 50 results.
- Server-side batching is more efficient than serial single-text inference.
- Per-request fixed cost (auth, rate-limit token, log entry) paid once.

For AgentGC's use case — embedding a query + maybe re-embedding a batch of memories — single-call would be sufficient *for retrieval*. But:

1. **M8b's M8b-C migration** needs to embed every existing `Memory` row when a fresh `PostgresStorage` opens with embedding-empty rows. Batch is mandatory.
2. **Future M9b workloads** (re-embedding on model change, bulk import) need batch.
3. **Cost discipline** — Mem0's `additive_extraction` pipeline at `main.py:770-782` shows batching is the standard pattern. We should default to it.

A trait that enforces single-call would force every batched workload to chunk-and-loop in the caller.

---

## Trait shape

```rust
// src/llm/embedder.rs (new)

/// Pluggable text embedder. Mirrors `LlmClient::complete` —
/// async + batch + provider-shaped error.
pub trait Embedder: Send + Sync {
    /// Embed a batch of texts. The returned `Vec<Vec<f32>>` has the
    /// same length and order as the input. Each inner vec has length
    /// `self.dimensions()`.
    ///
    /// Implementations should batch in a single HTTP request when the
    /// provider supports it (OpenAI, Voyage, Azure OpenAI, Cohere all
    /// do). For providers that don't support batching, the impl should
    /// loop internally — the trait shape doesn't promise atomicity,
    /// only that the input/output order matches.
    fn embed(&self, texts: Vec<String>)
        -> impl Future<Output = Result<Vec<Vec<f32>>, EmbedError>> + Send;

    /// Output dimension. Each embedding in `embed`'s return has this
    /// length. `PostgresStorage::open(url, dimensions)` must be called
    /// with this value or INSERTs against the `vector(N)` column will
    /// fail at write time.
    fn dimensions(&self) -> usize;
}

#[derive(Debug, thiserror::Error)]
pub enum EmbedError {
    /// Network / TLS / DNS failure.
    #[error("transport: {0}")]
    Transport(String),

    /// Provider returned a non-200 (auth, rate limit, server error).
    #[error("provider: {0}")]
    Provider(String),

    /// Response body was not the expected shape (parse / decode error).
    #[error("invalid response: {0}")]
    InvalidResponse(String),

    /// Caller passed a batch larger than the provider supports. Each
    /// impl documents its limit in rustdoc; callers should chunk before
    /// calling.
    #[error("batch size {got} exceeds provider limit {max}")]
    BatchTooLarge { got: usize, max: usize },
}
```

### Why `EmbedError` mirrors `LlmError`

The existing `LlmError` (Transport / Provider / InvalidResponse) is the right shape. We add `BatchTooLarge` because batch-aware callers can chunk on a documented limit (OpenAI = 2048, Voyage = 128, Azure = 16). This is a knob a single-call trait wouldn't need.

---

## Three pre-built impls

Following the `LlmClient` pattern (Anthropic + OpenAI + Azure ship in-tree), three embedders ship in M8b-B:

| Impl | Provider | Batch limit | Default dimensions |
|---|---|---|---|
| `OpenAIEmbedder` | api.openai.com | 2048 | 1536 (`text-embedding-3-small`) or 3072 (`text-embedding-3-large`) |
| `VoyageEmbedder` | api.voyageai.com | 128 | 1024 (`voyage-3`) |
| `AzureOpenAIEmbedder` | `{endpoint}/openai/deployments/{name}/embeddings` | 16 | per deployment |

The model identifier is set on the embedder at construction (`OpenAIEmbedder::new(api_key, "text-embedding-3-small")`), not per-call — keeps the trait surface stateless.

---

## What this does not decide

- Which embedding model is used in the LongMemEval benchmark — that's tuned in LME-B against the dev 50.
- Whether AgentGC should ship a self-hosted embedder for offline use — out of scope. Users wanting offline embeddings can implement the trait themselves over a local model.
- Whether re-embedding on model change is automatic — no. Callers handle migration. M8b ships the trait + adapters; bulk-rebuild tooling is M9-or-later.

---

## Reversibility

The async-batch shape is the more general form. A future "single-text" convenience method can be added as a default trait method (`fn embed_one(&self, text: &str)` that calls `self.embed(vec![text.to_string()]).await?.into_iter().next().unwrap()`). Going the other direction — relaxing async to sync — would break every existing caller. Locking async is the right one-way door.
