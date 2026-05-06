//! LLM client abstraction.
//!
//! Q1 locked: a trait + three pre-built first-class types
//! (`AnthropicClient`, `OpenAIClient`, `AzureOpenAIClient`) plus
//! `MockLlmClient` for tests. The trait stays minimal so AgentGC can
//! switch providers without touching the consolidation logic.

pub mod anthropic;
pub mod azure_openai;
pub mod embedder;
pub mod mock;
pub mod openai;
mod openai_shared;

pub use anthropic::AnthropicClient;
pub use azure_openai::AzureOpenAIClient;
pub use embedder::{
    AzureOpenAIEmbedder, EmbedError, Embedder, MockEmbedder, OpenAIEmbedder, VoyageEmbedder,
};
pub use mock::MockLlmClient;
pub use openai::OpenAIClient;

/// Default request timeout for every built-in LLM/embedder client.
///
/// Without an explicit timeout, `reqwest::Client::new()` waits forever
/// when a peer drops the TCP connection silently — observed in
/// production overnight runs (PID 23888, 2026-05-07: ingest stalled
/// at 34% on a hung Azure connection that never returned). 60 s is
/// long enough for normal chat completions and embeddings (P95 ~10 s)
/// while short enough that a stuck call surfaces quickly.
pub const HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Build a `reqwest::Client` with [`HTTP_TIMEOUT`] applied. Used by
/// every built-in LLM/embedder client. The `expect` is a documented
/// invariant: `reqwest`'s default builder cannot fail to construct
/// when only setting a timeout — failure here would mean the runtime
/// is fundamentally broken.
pub(crate) fn http_client_with_timeout() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .build()
        .expect("reqwest client must build with default TLS + timeout")
}

/// Errors produced by LLM clients.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// The provider responded with an error or non-2xx HTTP status.
    #[error("LLM provider error: {0}")]
    Provider(String),

    /// The provider's response did not match the expected shape (missing
    /// fields, malformed JSON, etc.).
    #[error("invalid LLM response: {0}")]
    InvalidResponse(String),

    /// Network / transport failure.
    #[error("LLM transport error: {0}")]
    Transport(String),
}

/// Convenience alias for `Result<T, LlmError>`.
pub type Result<T> = std::result::Result<T, LlmError>;

/// A single chat-style turn. `Role::System` is intentionally omitted —
/// system prompts are passed via `CompletionRequest::system` so adapters
/// can place them where each provider expects them (Anthropic top-level,
/// OpenAI as a `system`-role message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

/// User vs assistant. System prompts go elsewhere — see [`Message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

/// Everything an LLM call needs, provider-agnostic.
///
/// Adapters translate this struct into provider-specific JSON. Hyperparameters
/// like `temperature` and `top_p` are deliberately absent — `consolidate()`
/// controls these internally so callers cannot accidentally break compression.
#[derive(Debug, Clone)]
pub struct CompletionRequest {
    /// Provider's model identifier (e.g. `"claude-sonnet-4-5-20250929"`,
    /// `"gpt-5.5"`). For Azure, this is the deployment name.
    pub model: String,

    /// Optional system prompt. Adapters route this to the right place per
    /// provider conventions.
    pub system: Option<String>,

    /// User/assistant turns, ordered chronologically.
    pub messages: Vec<Message>,

    /// Maximum tokens the model may generate.
    pub max_tokens: u32,
}

/// What an LLM returns: just the assistant's text and token accounting.
///
/// Adapters extract `text` from provider-specific response shapes
/// (Anthropic's `content[0].text`, OpenAI's `choices[0].message.content`).
/// `input_tokens` and `output_tokens` are normalized — providers use
/// different field names for these.
#[derive(Debug, Clone)]
pub struct CompletionResponse {
    pub text: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
}

/// The contract every LLM client implements.
///
/// All methods are async. Native AFIT (Rust 1.75+) — no `async-trait`
/// macro overhead. Provider-specific clients implement this trait and
/// hide all the JSON/auth/version differences behind a uniform surface.
pub trait LlmClient: Send + Sync {
    /// Send a completion request and return the assistant's reply.
    fn complete(
        &self,
        request: CompletionRequest,
    ) -> impl Future<Output = Result<CompletionResponse>> + Send;
}
