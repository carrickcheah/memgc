//! Embedder trait + provider-specific implementations.
//!
//! Q9 locked: async + batch. Mirrors `LlmClient::complete` shape — every
//! provider speaks HTTP, every caller is a tokio runtime, and batching
//! amortizes per-call HTTP cost (one TLS handshake instead of N).
//!
//! Three pre-built impls ship in-tree (`OpenAIEmbedder`, `VoyageEmbedder`,
//! `AzureOpenAIEmbedder`); custom embedders implement [`Embedder`] directly.

pub mod azure_openai;
pub mod mock;
pub mod openai;
pub mod voyage;

pub use azure_openai::AzureOpenAIEmbedder;
pub use mock::MockEmbedder;
pub use openai::OpenAIEmbedder;
pub use voyage::VoyageEmbedder;

/// Errors produced by embedders. Mirrors `LlmError` shape so callers
/// can match on the same flat variants across LLM and embedder paths.
#[derive(Debug, thiserror::Error)]
pub enum EmbedError {
    /// Network / TLS / DNS failure.
    #[error("embedder transport: {0}")]
    Transport(String),

    /// Provider returned a non-2xx HTTP status (auth, rate limit, server error).
    #[error("embedder provider: {0}")]
    Provider(String),

    /// Response body did not match the expected JSON shape.
    #[error("invalid embedder response: {0}")]
    InvalidResponse(String),

    /// Caller passed a batch larger than the provider supports.
    /// Each impl's rustdoc documents its hard limit.
    #[error("batch size {got} exceeds provider limit {max}")]
    BatchTooLarge {
        /// Size of the batch the caller submitted.
        got: usize,
        /// Provider-imposed maximum.
        max: usize,
    },
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, EmbedError>;

/// The contract every embedder implements.
///
/// **Async + batch.** Send `Vec<String>` in, get `Vec<Vec<f32>>` back
/// in the same order. Implementations should batch in a single HTTP
/// request when the provider supports it; for providers that don't,
/// the impl should loop internally — the trait shape doesn't promise
/// atomicity, only that input/output ordering matches.
///
/// Native AFIT (Rust 1.75+) means no `async-trait` macro overhead.
pub trait Embedder: Send + Sync {
    /// Embed a batch of texts. Output length and order matches input.
    fn embed(&self, texts: Vec<String>) -> impl Future<Output = Result<Vec<Vec<f32>>>> + Send;

    /// Output vector dimensions. `PostgresStorage::open(url, dimensions)`
    /// must agree with this value or INSERTs against the `vector(N)`
    /// column will fail at write time.
    fn dimensions(&self) -> usize;
}
