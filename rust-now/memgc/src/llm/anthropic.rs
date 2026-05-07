//! Anthropic Messages API client.
//!
//! Endpoint: `POST https://api.anthropic.com/v1/messages`. Auth via the
//! `x-api-key` header. Q1-locked schema verified against the official
//! Anthropic SDK docs.

use super::{CompletionRequest, CompletionResponse, LlmClient, LlmError, Result, Role};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};

/// Default API endpoint. Override via [`AnthropicClient::with_base_url`]
/// for testing against a mock server.
const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// Required header pinning the wire-format version. Anthropic uses date
/// strings; this is the long-standing GA version.
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// HTTP client for the Anthropic Messages API.
pub struct AnthropicClient {
    api_key: String,
    base_url: String,
    http: reqwest::Client,
}

impl AnthropicClient {
    /// Construct with an API key. Uses the official endpoint.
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

    /// Build the auth + version headers Anthropic requires. Mirrors the
    /// `auth_header()` factor in `OpenAIClient` and `AzureOpenAIClient`
    /// for symmetry across the three first-class clients.
    fn auth_headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("x-api-key"),
            HeaderValue::from_str(&self.api_key).map_err(|e| LlmError::Transport(e.to_string()))?,
        );
        headers.insert(
            HeaderName::from_static("anthropic-version"),
            HeaderValue::from_static(ANTHROPIC_VERSION),
        );
        Ok(headers)
    }
}

impl LlmClient for AnthropicClient {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse> {
        let url = format!("{}/v1/messages", self.base_url);
        let body = build_request_body(&request);
        let headers = self.auth_headers()?;

        let response = self
            .http
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|e| LlmError::Transport(e.to_string()))?;

        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| LlmError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(LlmError::Provider(format!("HTTP {status}: {text}")));
        }

        let parsed: AnthropicResponse = serde_json::from_str(&text)
            .map_err(|e| LlmError::InvalidResponse(format!("{e}: body={text}")))?;

        parse_response(parsed)
    }
}

/// Build the JSON body for the Anthropic Messages API. Pulled out as a
/// pure function so tests can verify the wire format without a network call.
fn build_request_body(request: &CompletionRequest) -> AnthropicRequest {
    AnthropicRequest {
        model: request.model.clone(),
        max_tokens: request.max_tokens,
        system: request.system.clone(),
        messages: request
            .messages
            .iter()
            .map(|m| AnthropicMessage {
                role: match m.role {
                    Role::User => "user",
                    Role::Assistant => "assistant",
                },
                content: m.content.clone(),
            })
            .collect(),
    }
}

/// Extract the assistant text and token counts from Anthropic's response.
///
/// Skips non-text content blocks (e.g. `tool_use`, `thinking`, future
/// types) and returns the first `text` block. This is the forward-compat
/// path: when Anthropic adds new content-block types, our deserializer
/// classifies them as `Unknown` (via `#[serde(other)]`) and we skip them
/// rather than failing the whole response.
fn parse_response(parsed: AnthropicResponse) -> Result<CompletionResponse> {
    let text = parsed
        .content
        .into_iter()
        .find_map(|block| match block {
            ContentBlock::Text { text } => Some(text),
            ContentBlock::Unknown => None,
        })
        .ok_or_else(|| LlmError::InvalidResponse("response had no text content block".into()))?;

    Ok(CompletionResponse {
        text,
        input_tokens: parsed.usage.input_tokens,
        output_tokens: parsed.usage.output_tokens,
    })
}

#[derive(Serialize)]
struct AnthropicRequest {
    model: String,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    messages: Vec<AnthropicMessage>,
}

#[derive(Serialize)]
struct AnthropicMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct AnthropicResponse {
    content: Vec<ContentBlock>,
    usage: Usage,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ContentBlock {
    Text {
        text: String,
    },
    /// Catches `tool_use`, `thinking`, and any future content-block types
    /// Anthropic adds. Without this, a response that mixes a `text` block
    /// with a `tool_use` block (legal in extended-thinking responses)
    /// would fail deserialization entirely. With it, we skip non-text
    /// blocks gracefully.
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: u32,
    output_tokens: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::Message;
    use serde_json::json;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn req_one(text: &str) -> CompletionRequest {
        CompletionRequest {
            model: "claude-sonnet-4-5-20250929".into(),
            system: Some("you are helpful".into()),
            messages: vec![Message {
                role: Role::User,
                content: text.into(),
            }],
            max_tokens: 1024,
        }
    }

    #[test]
    fn build_request_body_includes_top_level_system() {
        // Anthropic puts `system` at the top level (NOT in messages).
        // Lock it down — accidental refactors that move it into messages
        // will fail this assertion.
        let req = req_one("hello");
        let body = build_request_body(&req);
        assert_eq!(body.system.as_deref(), Some("you are helpful"));
        assert_eq!(body.messages.len(), 1);
        assert_eq!(body.messages[0].role, "user");
        assert_eq!(body.messages[0].content, "hello");
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["system"], "you are helpful");
        assert_eq!(json["model"], "claude-sonnet-4-5-20250929");
        assert_eq!(json["max_tokens"], 1024);
    }

    #[test]
    fn build_request_body_omits_system_when_none() {
        let mut req = req_one("hello");
        req.system = None;
        let body = build_request_body(&req);
        let json = serde_json::to_value(&body).unwrap();
        assert!(
            json.get("system").is_none(),
            "system field must be skipped when None"
        );
    }

    #[test]
    fn parse_response_extracts_text_and_tokens() {
        let parsed = AnthropicResponse {
            content: vec![ContentBlock::Text {
                text: "the answer is YAML".into(),
            }],
            usage: Usage {
                input_tokens: 17,
                output_tokens: 42,
            },
        };
        let resp = parse_response(parsed).unwrap();
        assert_eq!(resp.text, "the answer is YAML");
        assert_eq!(resp.input_tokens, 17);
        assert_eq!(resp.output_tokens, 42);
    }

    #[test]
    fn parse_response_errors_when_no_text_block() {
        let parsed = AnthropicResponse {
            content: vec![],
            usage: Usage {
                input_tokens: 0,
                output_tokens: 0,
            },
        };
        let err = parse_response(parsed).unwrap_err();
        assert!(matches!(err, LlmError::InvalidResponse(_)));
    }

    #[test]
    fn parse_response_skips_unknown_content_blocks() {
        // Real-world Anthropic responses can mix `tool_use` or `thinking`
        // blocks with the `text` block. Forward-compat: skip Unknown
        // variants and return the first Text we find.
        let parsed = AnthropicResponse {
            content: vec![
                ContentBlock::Unknown,
                ContentBlock::Text {
                    text: "the actual answer".into(),
                },
                ContentBlock::Unknown,
            ],
            usage: Usage {
                input_tokens: 5,
                output_tokens: 3,
            },
        };
        let resp = parse_response(parsed).unwrap();
        assert_eq!(resp.text, "the actual answer");
    }

    #[test]
    fn deserialize_unknown_content_type_does_not_fail_response() {
        // A real wire payload with a non-text block alongside text must
        // deserialize cleanly — without #[serde(other)] this used to
        // explode the whole response.
        let body = r#"{
            "content": [
                {"type": "thinking", "thinking": "reasoning..."},
                {"type": "text", "text": "the answer"}
            ],
            "usage": {"input_tokens": 10, "output_tokens": 4}
        }"#;
        let parsed: AnthropicResponse = serde_json::from_str(body).unwrap();
        let resp = parse_response(parsed).unwrap();
        assert_eq!(resp.text, "the answer");
    }

    #[tokio::test]
    async fn http_request_sends_required_headers_and_body() {
        let server = MockServer::start().await;
        let response_body = json!({
            "content": [{"type": "text", "text": "compressed yaml here"}],
            "usage": {"input_tokens": 100, "output_tokens": 50}
        });
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .and(header("x-api-key", "test-key-123"))
            .and(header("anthropic-version", "2023-06-01"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response_body))
            .mount(&server)
            .await;

        let client = AnthropicClient::new("test-key-123").with_base_url(server.uri());
        let resp = client.complete(req_one("compress this")).await.unwrap();

        assert_eq!(resp.text, "compressed yaml here");
        assert_eq!(resp.input_tokens, 100);
        assert_eq!(resp.output_tokens, 50);
    }

    #[tokio::test]
    async fn http_error_status_becomes_provider_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(r#"{"error":{"message":"invalid api key"}}"#),
            )
            .mount(&server)
            .await;

        let client = AnthropicClient::new("bad-key").with_base_url(server.uri());
        let err = client.complete(req_one("anything")).await.unwrap_err();
        assert!(matches!(err, LlmError::Provider(_)));
    }
}
