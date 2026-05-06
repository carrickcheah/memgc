//! Azure OpenAI Chat Completions client.
//!
//! Endpoint pattern:
//! `POST {endpoint}/openai/deployments/{deployment}/chat/completions?api-version={version}`
//!
//! Auth via the `api-key` header (NOT `Authorization: Bearer` — that's the
//! single most-confused difference between Azure OpenAI and vanilla OpenAI).
//!
//! The `model` field on [`CompletionRequest`] is interpreted as the deployment
//! name in this client. (Azure routes by deployment URL; the JSON `model`
//! field is also the deployment name and the underlying model version is
//! resolved by Azure from the deployment configuration.)

use super::openai_shared::{OpenAIRequest, build_request_body, http_post, parse_response};
use super::{CompletionRequest, CompletionResponse, LlmClient, LlmError, Result};
use reqwest::header::{HeaderMap, HeaderValue};

/// HTTP client for Azure OpenAI deployments.
pub struct AzureOpenAIClient {
    api_key: String,
    /// The Azure resource endpoint, e.g.
    /// `"https://my-resource.cognitiveservices.azure.com"`. Trailing slash
    /// optional — we strip it.
    endpoint: String,
    /// The deployment name (e.g. `"gpt-5.5"`).
    deployment: String,
    /// Azure API version, e.g. `"2025-04-01-preview"`.
    api_version: String,
    http: reqwest::Client,
}

impl AzureOpenAIClient {
    /// Construct with the four pieces of Azure-specific configuration.
    pub fn new(
        api_key: impl Into<String>,
        endpoint: impl Into<String>,
        deployment: impl Into<String>,
        api_version: impl Into<String>,
    ) -> Self {
        let endpoint = endpoint.into();
        Self {
            api_key: api_key.into(),
            endpoint: endpoint.trim_end_matches('/').to_string(),
            deployment: deployment.into(),
            api_version: api_version.into(),
            http: super::http_client_with_timeout(),
        }
    }

    fn build_url(&self) -> String {
        format!(
            "{}/openai/deployments/{}/chat/completions?api-version={}",
            self.endpoint, self.deployment, self.api_version
        )
    }

    fn auth_header(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(
            "api-key",
            HeaderValue::from_str(&self.api_key).map_err(|e| LlmError::Transport(e.to_string()))?,
        );
        Ok(headers)
    }
}

impl LlmClient for AzureOpenAIClient {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse> {
        let url = self.build_url();
        let body: OpenAIRequest = build_request_body(&request);
        let headers = self.auth_header()?;
        let parsed = http_post(&self.http, &url, headers, &body).await?;
        parse_response(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{Message, Role};
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn req_one(text: &str) -> CompletionRequest {
        CompletionRequest {
            model: "gpt-5.5".into(),
            system: Some("you are AgentGC".into()),
            messages: vec![Message {
                role: Role::User,
                content: text.into(),
            }],
            max_tokens: 1024,
        }
    }

    #[test]
    fn build_url_strips_trailing_slash_and_includes_api_version() {
        let client = AzureOpenAIClient::new(
            "k",
            "https://my-resource.cognitiveservices.azure.com/",
            "gpt-5.5",
            "2025-04-01-preview",
        );
        let url = client.build_url();
        assert_eq!(
            url,
            "https://my-resource.cognitiveservices.azure.com/openai/deployments/gpt-5.5/chat/completions?api-version=2025-04-01-preview"
        );
    }

    #[tokio::test]
    async fn http_request_uses_api_key_header_and_deployment_url() {
        // Azure's three distinguishing features all in one test:
        // 1. URL contains /openai/deployments/{name}
        // 2. api-version query param
        // 3. api-key header (NOT Authorization Bearer)
        let server = MockServer::start().await;
        let response_body = json!({
            "id": "chatcmpl-azure",
            "object": "chat.completion",
            "created": 1234,
            "model": "gpt-5.5",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "yaml here"},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 50, "completion_tokens": 12, "total_tokens": 62}
        });
        Mock::given(method("POST"))
            .and(path("/openai/deployments/gpt-5.5/chat/completions"))
            .and(query_param("api-version", "2025-04-01-preview"))
            .and(header("api-key", "azure-secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response_body))
            .mount(&server)
            .await;

        let client = AzureOpenAIClient::new(
            "azure-secret",
            server.uri(),
            "gpt-5.5",
            "2025-04-01-preview",
        );
        let resp = client.complete(req_one("compress")).await.unwrap();
        assert_eq!(resp.text, "yaml here");
        assert_eq!(resp.input_tokens, 50);
        assert_eq!(resp.output_tokens, 12);
    }
}
