//! Azure OpenAI Embeddings client.
//!
//! Endpoint:
//! `POST {endpoint}/openai/deployments/{deployment}/embeddings?api-version={version}`.
//! Auth: `api-key: <key>` header (Azure-specific). JSON shape is
//! identical to vanilla OpenAI, so we delegate to the request/response
//! types in [`super::openai`].

use super::openai::{EmbedRequest, http_post};
use super::{EmbedError, Embedder, Result};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

/// Provider's hard limit per request — Azure OpenAI is more
/// conservative than vanilla OpenAI (16 vs 2048).
const MAX_BATCH_SIZE: usize = 16;

/// HTTP client for Azure OpenAI's Embeddings deployment.
pub struct AzureOpenAIEmbedder {
    api_key: String,
    endpoint: String,
    deployment: String,
    api_version: String,
    dimensions: usize,
    http: reqwest::Client,
}

impl AzureOpenAIEmbedder {
    /// Construct from Azure OpenAI deployment parameters. `endpoint` is
    /// the resource URL like `https://x.cognitiveservices.azure.com`;
    /// `deployment` is the embeddings deployment name; `api_version`
    /// follows the Azure date format like `"2025-04-01-preview"`.
    pub fn new(
        api_key: impl Into<String>,
        endpoint: impl Into<String>,
        deployment: impl Into<String>,
        api_version: impl Into<String>,
        dimensions: usize,
    ) -> Self {
        Self {
            api_key: api_key.into(),
            endpoint: endpoint.into(),
            deployment: deployment.into(),
            api_version: api_version.into(),
            dimensions,
            http: super::super::http_client_with_timeout(),
        }
    }
}

impl Embedder for AzureOpenAIEmbedder {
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
        let api_key_header = HeaderName::from_static("api-key");
        let api_key_value = HeaderValue::from_str(&self.api_key)
            .map_err(|e| EmbedError::Transport(format!("invalid api key: {e}")))?;
        headers.insert(api_key_header, api_key_value);

        let body = EmbedRequest {
            // Azure ignores `model` in the body (the deployment name in
            // the URL is the source of truth) but we still send it for
            // symmetry with vanilla OpenAI.
            model: self.deployment.clone(),
            input: texts,
        };
        let url = format!(
            "{}/openai/deployments/{}/embeddings?api-version={}",
            self.endpoint.trim_end_matches('/'),
            self.deployment,
            self.api_version,
        );

        let parsed = http_post(&self.http, &url, headers, &body).await?;
        Ok(parsed.into_embeddings())
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn embed_uses_api_key_header_and_deployment_url() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/openai/deployments/text-emb-3/embeddings"))
            .and(query_param("api-version", "2025-04-01-preview"))
            .and(header("api-key", "azure-secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [
                    { "index": 0, "embedding": [0.1, 0.2] }
                ]
            })))
            .mount(&server)
            .await;

        let emb = AzureOpenAIEmbedder::new(
            "azure-secret",
            server.uri(),
            "text-emb-3",
            "2025-04-01-preview",
            2,
        );
        let out = emb.embed(vec!["one".into()]).await.unwrap();
        assert_eq!(out, vec![vec![0.1, 0.2]]);
    }

    #[tokio::test]
    async fn batch_above_16_rejects_before_http() {
        let emb = AzureOpenAIEmbedder::new(
            "k",
            "https://x.cognitiveservices.azure.com",
            "deploy",
            "2025-04-01-preview",
            1536,
        );
        let huge: Vec<String> = (0..20).map(|i| format!("doc{i}")).collect();
        let err = emb.embed(huge).await.unwrap_err();
        assert!(matches!(
            err,
            EmbedError::BatchTooLarge { got: 20, max: 16 }
        ));
    }
}
