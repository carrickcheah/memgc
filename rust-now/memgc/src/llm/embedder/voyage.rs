//! Voyage AI Embeddings client.
//!
//! Endpoint: `POST https://api.voyageai.com/v1/embeddings`. Auth via
//! `Authorization: Bearer <key>`. JSON shape is OpenAI-compatible
//! (data[].embedding) but the response also includes `model` and
//! `usage` fields we ignore.

use super::{EmbedError, Embedder, Result};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

const DEFAULT_BASE_URL: &str = "https://api.voyageai.com";

/// Voyage caps batch at 128 per docs.
const MAX_BATCH_SIZE: usize = 128;

/// HTTP client for the Voyage AI Embeddings API.
pub struct VoyageEmbedder {
    api_key: String,
    base_url: String,
    model: String,
    dimensions: usize,
    http: reqwest::Client,
}

impl VoyageEmbedder {
    /// Construct with an API key, model (e.g. `"voyage-3"`), and
    /// dimensions (1024 for `voyage-3` as of 2026-05).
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

impl Embedder for VoyageEmbedder {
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

        let body = VoyageRequest {
            model: self.model.clone(),
            input: texts,
        };
        let url = format!("{}/v1/embeddings", self.base_url);

        let response = self
            .http
            .post(&url)
            .headers(headers)
            .json(&body)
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

        let mut parsed: VoyageResponse = serde_json::from_str(&text)
            .map_err(|e| EmbedError::InvalidResponse(format!("{e}: body={text}")))?;
        parsed.data.sort_by_key(|d| d.index);
        Ok(parsed.data.into_iter().map(|d| d.embedding).collect())
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }
}

#[derive(Serialize)]
struct VoyageRequest {
    model: String,
    input: Vec<String>,
}

#[derive(Deserialize)]
struct VoyageResponse {
    data: Vec<VoyageDatum>,
}

#[derive(Deserialize)]
struct VoyageDatum {
    index: usize,
    embedding: Vec<f32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn embed_returns_ordered_vectors() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/embeddings"))
            .and(header("authorization", "Bearer voyage-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [
                    { "index": 0, "embedding": [0.7, 0.8, 0.9] }
                ],
                "model": "voyage-3",
                "usage": { "total_tokens": 4 }
            })))
            .mount(&server)
            .await;

        let emb = VoyageEmbedder::new("voyage-key", "voyage-3", 3).with_base_url(server.uri());
        let out = emb.embed(vec!["hello".into()]).await.unwrap();
        assert_eq!(out, vec![vec![0.7, 0.8, 0.9]]);
        assert_eq!(emb.dimensions(), 3);
    }

    #[tokio::test]
    async fn batch_above_128_rejects_before_http() {
        let emb = VoyageEmbedder::new("k", "voyage-3", 1024);
        let huge: Vec<String> = (0..200).map(|i| format!("doc{i}")).collect();
        let err = emb.embed(huge).await.unwrap_err();
        assert!(matches!(
            err,
            EmbedError::BatchTooLarge { got: 200, max: 128 }
        ));
    }
}
