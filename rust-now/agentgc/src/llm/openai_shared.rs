//! Shared OpenAI-shape request/response helpers.
//!
//! Vanilla OpenAI and Azure OpenAI use the same JSON shape; only the URL
//! and auth header differ. Both clients delegate to these helpers so the
//! JSON contract lives in exactly one place.

use super::{CompletionRequest, CompletionResponse, LlmError, Result, Role};
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};

/// Build the JSON body for an OpenAI-shape chat completion request.
///
/// Note: OpenAI puts the system prompt in `messages` as a `role: "system"`
/// entry (unlike Anthropic, which uses a top-level `system` field). If the
/// `CompletionRequest::system` is `Some`, we prepend a system message.
pub(super) fn build_request_body(request: &CompletionRequest) -> OpenAIRequest {
    let mut messages: Vec<OpenAIMessage> = Vec::with_capacity(request.messages.len() + 1);
    if let Some(system) = &request.system {
        messages.push(OpenAIMessage {
            role: "system",
            content: system.clone(),
        });
    }
    for m in &request.messages {
        messages.push(OpenAIMessage {
            role: match m.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            },
            content: m.content.clone(),
        });
    }
    OpenAIRequest {
        model: request.model.clone(),
        messages,
        max_completion_tokens: request.max_tokens,
    }
}

/// Send the request and return the parsed response JSON. Common HTTP path
/// for both vanilla OpenAI and Azure — only the URL and auth header differ.
pub(super) async fn http_post(
    http: &reqwest::Client,
    url: &str,
    headers: HeaderMap,
    body: &OpenAIRequest,
) -> Result<OpenAIResponse> {
    let response = http
        .post(url)
        .headers(headers)
        .json(body)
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

    serde_json::from_str::<OpenAIResponse>(&text)
        .map_err(|e| LlmError::InvalidResponse(format!("{e}: body={text}")))
}

/// Extract assistant text and token counts from an OpenAI-shape response.
pub(super) fn parse_response(parsed: OpenAIResponse) -> Result<CompletionResponse> {
    let choice = parsed
        .choices
        .into_iter()
        .next()
        .ok_or_else(|| LlmError::InvalidResponse("response had no choices".into()))?;

    let text = choice
        .message
        .content
        .ok_or_else(|| LlmError::InvalidResponse("choice had no content".into()))?;

    Ok(CompletionResponse {
        text,
        input_tokens: parsed.usage.prompt_tokens,
        output_tokens: parsed.usage.completion_tokens,
    })
}

#[derive(Serialize)]
pub(super) struct OpenAIRequest {
    model: String,
    messages: Vec<OpenAIMessage>,
    // `max_completion_tokens` is the modern field name. Required by
    // gpt-5+ and o-series models (which reject `max_tokens` with HTTP
    // 400). Older models (gpt-4-turbo, gpt-3.5-turbo) also accept it.
    // We use the new name unconditionally; if a deployment is so old
    // it only accepts `max_tokens`, the caller can pin to the
    // Anthropic client or wait for a versioned-field upgrade.
    max_completion_tokens: u32,
}

#[derive(Serialize)]
struct OpenAIMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
pub(super) struct OpenAIResponse {
    choices: Vec<Choice>,
    usage: Usage,
}

#[derive(Deserialize)]
struct Choice {
    message: ResponseMessage,
}

#[derive(Deserialize)]
struct ResponseMessage {
    /// Optional because some response shapes (e.g. tool calls only)
    /// have null content. For our use case (consolidate text), we error
    /// out if it's missing.
    content: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    prompt_tokens: u32,
    completion_tokens: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::Message;

    fn req_one(content: &str, system: Option<&str>) -> CompletionRequest {
        CompletionRequest {
            model: "test-model".into(),
            system: system.map(String::from),
            messages: vec![Message {
                role: Role::User,
                content: content.into(),
            }],
            max_tokens: 100,
        }
    }

    #[test]
    fn build_request_body_prepends_system_message_when_present() {
        // OpenAI shape: system goes IN messages (unlike Anthropic where
        // it's top-level). Lock this down.
        let body = build_request_body(&req_one("hello", Some("you are AgentGC")));
        assert_eq!(body.messages.len(), 2);
        assert_eq!(body.messages[0].role, "system");
        assert_eq!(body.messages[0].content, "you are AgentGC");
        assert_eq!(body.messages[1].role, "user");
        assert_eq!(body.messages[1].content, "hello");
    }

    #[test]
    fn build_request_body_omits_system_message_when_none() {
        let body = build_request_body(&req_one("hello", None));
        assert_eq!(body.messages.len(), 1);
        assert_eq!(body.messages[0].role, "user");
    }

    #[test]
    fn parse_response_extracts_first_choice() {
        let parsed = OpenAIResponse {
            choices: vec![Choice {
                message: ResponseMessage {
                    content: Some("hello".into()),
                },
            }],
            usage: Usage {
                prompt_tokens: 10,
                completion_tokens: 5,
            },
        };
        let resp = parse_response(parsed).unwrap();
        assert_eq!(resp.text, "hello");
        assert_eq!(resp.input_tokens, 10);
        assert_eq!(resp.output_tokens, 5);
    }

    #[test]
    fn parse_response_errors_when_no_choices() {
        let parsed = OpenAIResponse {
            choices: vec![],
            usage: Usage {
                prompt_tokens: 0,
                completion_tokens: 0,
            },
        };
        let err = parse_response(parsed).unwrap_err();
        assert!(matches!(err, LlmError::InvalidResponse(_)));
    }

    #[test]
    fn parse_response_errors_when_content_is_null() {
        let parsed = OpenAIResponse {
            choices: vec![Choice {
                message: ResponseMessage { content: None },
            }],
            usage: Usage {
                prompt_tokens: 1,
                completion_tokens: 0,
            },
        };
        let err = parse_response(parsed).unwrap_err();
        assert!(matches!(err, LlmError::InvalidResponse(_)));
    }
}
