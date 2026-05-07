//! Vanilla OpenAI Chat Completions client.
//!
//! Endpoint: `POST https://api.openai.com/v1/chat/completions`. Auth via
//! `Authorization: Bearer <key>`. The shared OpenAI-shape helpers in
//! `super::openai_shared` are reused by `AzureOpenAIClient` (Azure uses
//! the same JSON shape with a different URL pattern and auth header).

use super::openai_shared::{OpenAIRequest, build_request_body, http_post, parse_response};
use super::{CompletionRequest, CompletionResponse, LlmClient, LlmError, Result};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};

/// Default API endpoint. Override via [`OpenAIClient::with_base_url`]
/// for testing against a mock server.
const DEFAULT_BASE_URL: &str = "https://api.openai.com";

/// HTTP client for the vanilla OpenAI Chat Completions API.
pub struct OpenAIClient {
    api_key: String,
    base_url: String,
    http: reqwest::Client,
}

impl OpenAIClient {
    /// Construct with an API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_string(),
            http: super::http_client_with_timeout(),
        }
    }

    /// Override the API endpoint (for tests / mock servers).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    fn auth_header(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let value = format!("Bearer {}", self.api_key);
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&value).map_err(|e| LlmError::Transport(e.to_string()))?,
        );
        Ok(headers)
    }
}

impl LlmClient for OpenAIClient {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse> {
        let url = format!("{}/v1/chat/completions", self.base_url);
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
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn req_one(text: &str) -> CompletionRequest {
        CompletionRequest {
            model: "gpt-5.5".into(),
            system: Some("you are helpful".into()),
            messages: vec![Message {
                role: Role::User,
                content: text.into(),
            }],
            max_tokens: 1024,
        }
    }

    #[tokio::test]
    async fn http_request_sends_bearer_auth_and_body() {
        let server = MockServer::start().await;
        let response_body = json!({
            "id": "chatcmpl-xyz",
            "object": "chat.completion",
            "created": 1234567890,
            "model": "gpt-5.5",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "ok"},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 12, "completion_tokens": 7, "total_tokens": 19}
        });
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(header("Authorization", "Bearer test-key-123"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response_body))
            .mount(&server)
            .await;

        let client = OpenAIClient::new("test-key-123").with_base_url(server.uri());
        let resp = client.complete(req_one("hi")).await.unwrap();
        assert_eq!(resp.text, "ok");
        assert_eq!(resp.input_tokens, 12);
        assert_eq!(resp.output_tokens, 7);
    }

    #[tokio::test]
    async fn http_error_status_becomes_provider_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
            .mount(&server)
            .await;

        let client = OpenAIClient::new("k").with_base_url(server.uri());
        let err = client.complete(req_one("hi")).await.unwrap_err();
        assert!(matches!(err, LlmError::Provider(_)));
    }
}
