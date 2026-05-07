//! Vanilla OpenAI Embeddings client.
//!
//! Endpoint: `POST https://api.openai.com/v1/embeddings`. Auth via
//! `Authorization: Bearer <key>`. Same JSON shape as Azure OpenAI's
//! embeddings endpoint — see `azure_openai.rs` which delegates to the
//! request/response types defined here.

use super::{EmbedError, Embedder, Result};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

/// Default API endpoint. Override via [`OpenAIEmbedder::with_base_url`]
/// for testing against a mock server.
const DEFAULT_BASE_URL: &str = "https://api.openai.com";

/// Provider's hard limit per request (per OpenAI docs as of 2026-05).
const MAX_BATCH_SIZE: usize = 2048;

/// HTTP client for the vanilla OpenAI Embeddings API.
pub struct OpenAIEmbedder {
    api_key: String,
    base_url: String,
    model: String,
    dimensions: usize,
    http: reqwest::Client,
}

impl OpenAIEmbedder {
    /// Construct with an API key, model, and output dimensions. Pass
    /// the model identifier OpenAI publishes (e.g.
    /// `"text-embedding-3-small"` → 1536, `"text-embedding-3-large"` →
    /// 3072). Dimensions must match the model output, or
    /// `PostgresStorage` writes will fail at the `vector(N)` constraint.
    pub fn new(api_key: impl Into<String>, model: impl Into<String>, dimensions: usize) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_string(),
            model: model.into(),
            dimensions,
            http: super::super::http_client_with_timeout(),
        }
    }

    /// Override the API endpoint (for tests / mock servers).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }
}

impl Embedder for OpenAIEmbedder {
    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        if texts.len() > MAX_BATCH_SIZE {
            return Err(EmbedError::BatchTooLarge {
                got: texts.len(),
                max: MAX_BATCH_SIZE,
            });
        }
        if texts.is_empty() {
            return Ok(Vec::new());
        }

        let mut headers = HeaderMap::new();
        let auth = HeaderValue::from_str(&format!("Bearer {}", self.api_key))
            .map_err(|e| EmbedError::Transport(format!("invalid api key: {e}")))?;
        headers.insert(AUTHORIZATION, auth);

        let body = EmbedRequest {
            model: self.model.clone(),
            input: texts,
        };
        let url = format!("{}/v1/embeddings", self.base_url);

        let parsed = http_post(&self.http, &url, headers, &body).await?;
        Ok(parsed.into_embeddings())
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }
}

/// OpenAI-shape embedding request body. Public to the embedder
/// submodule because `azure_openai.rs` reuses it.
#[derive(Serialize)]
pub(super) struct EmbedRequest {
    pub model: String,
    pub input: Vec<String>,
}

/// OpenAI-shape embedding response body. Public to the embedder
/// submodule because `azure_openai.rs` reuses it.
#[derive(Deserialize)]
pub(super) struct EmbedResponse {
    data: Vec<EmbedDatum>,
}

#[derive(Deserialize)]
struct EmbedDatum {
    index: usize,
    embedding: Vec<f32>,
}

impl EmbedResponse {
    /// Sort response data by `index` (the API documents in-order
    /// returns, but sort defensively) and project to `Vec<Vec<f32>>`.
    pub(super) fn into_embeddings(mut self) -> Vec<Vec<f32>> {
        self.data.sort_by_key(|d| d.index);
        self.data.into_iter().map(|d| d.embedding).collect()
    }
}

/// Shared OpenAI-shape HTTP POST. Used by both this client and
/// `AzureOpenAIEmbedder` (they share JSON shape; only URL + auth differ).
pub(super) async fn http_post(
    http: &reqwest::Client,
    url: &str,
    headers: HeaderMap,
    body: &EmbedRequest,
) -> Result<EmbedResponse> {
    let response = http
        .post(url)
        .headers(headers)
        .json(body)
        .send()
        .await
        .map_err(|e| EmbedError::Transport(e.to_string()))?;

    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| EmbedError::Transport(e.to_string()))?;

    if !status.is_success() {
        return Err(EmbedError::Provider(format!("HTTP {status}: {text}")));
    }

    serde_json::from_str::<EmbedResponse>(&text)
        .map_err(|e| EmbedError::InvalidResponse(format!("{e}: body={text}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn embed_sends_bearer_auth_and_returns_ordered_vectors() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/embeddings"))
            .and(header("authorization", "Bearer sk-test"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [
                    { "index": 1, "embedding": [0.4, 0.5, 0.6] },
                    { "index": 0, "embedding": [0.1, 0.2, 0.3] },
                ]
            })))
            .mount(&server)
            .await;

        let emb =
            OpenAIEmbedder::new("sk-test", "text-embedding-3-small", 3).with_base_url(server.uri());
        let out = emb
            .embed(vec!["first".into(), "second".into()])
            .await
            .unwrap();

        // Out-of-order response data must be re-sorted by `index`.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], vec![0.1, 0.2, 0.3]);
        assert_eq!(out[1], vec![0.4, 0.5, 0.6]);
        assert_eq!(emb.dimensions(), 3);
    }

    #[tokio::test]
    async fn http_error_status_becomes_provider_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limit"))
            .mount(&server)
            .await;

        let emb =
            OpenAIEmbedder::new("k", "text-embedding-3-small", 1536).with_base_url(server.uri());
        let err = emb.embed(vec!["x".into()]).await.unwrap_err();
        assert!(matches!(err, EmbedError::Provider(_)));
    }

    #[tokio::test]
    async fn batch_too_large_short_circuits_before_http() {
        // No mock server — the function must reject on size before any
        // HTTP attempt. If it tried to dial, this test would hang.
        let emb = OpenAIEmbedder::new("k", "text-embedding-3-small", 1536);
        let huge: Vec<String> = (0..3000).map(|i| format!("doc{i}")).collect();
        let err = emb.embed(huge).await.unwrap_err();
        assert!(matches!(
            err,
            EmbedError::BatchTooLarge {
                got: 3000,
                max: 2048
            }
        ));
    }

    #[tokio::test]
    async fn empty_input_returns_empty_no_http() {
        // Same as above: empty batch must not HTTP at all.
        let emb = OpenAIEmbedder::new("k", "text-embedding-3-small", 1536);
        let out = emb.embed(Vec::new()).await.unwrap();
        assert!(out.is_empty());
    }
}
