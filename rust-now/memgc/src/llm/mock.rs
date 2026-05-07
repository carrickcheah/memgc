//! Mock `LlmClient` for testing. Returns canned responses in order and
//! records every received request so tests can introspect what the
//! consolidation prompt actually looked like.

use super::{CompletionRequest, CompletionResponse, LlmClient, LlmError, Result};
use std::collections::VecDeque;
use std::sync::Mutex;

/// A test double for [`LlmClient`].
///
/// Construct with a queue of canned response strings; each call to
/// `complete()` pops the next one. Requests are recorded so tests can
/// assert on prompt structure, model name, etc.
pub struct MockLlmClient {
    responses: Mutex<VecDeque<String>>,
    received: Mutex<Vec<CompletionRequest>>,
}

impl MockLlmClient {
    /// Construct with a queue of canned responses (FIFO).
    pub fn new(responses: Vec<String>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
            received: Mutex::new(Vec::new()),
        }
    }

    /// Convenience: construct with a single canned response.
    pub fn with_response(response: impl Into<String>) -> Self {
        Self::new(vec![response.into()])
    }

    /// Most recent request received, if any.
    pub fn last_request(&self) -> Option<CompletionRequest> {
        self.received.lock().unwrap().last().cloned()
    }

    /// All requests received, in order.
    pub fn all_requests(&self) -> Vec<CompletionRequest> {
        self.received.lock().unwrap().clone()
    }

    /// Number of requests this mock has handled.
    pub fn call_count(&self) -> usize {
        self.received.lock().unwrap().len()
    }
}

/// Rough chars/4 approximation that matches tiktoken-rs ballpark for
/// English. Saturates rather than panicking on absurdly large inputs.
fn approx_tokens(byte_len: usize) -> u32 {
    u32::try_from(byte_len / 4).unwrap_or(u32::MAX)
}

impl LlmClient for MockLlmClient {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse> {
        self.received.lock().unwrap().push(request.clone());

        let text =
            self.responses.lock().unwrap().pop_front().ok_or_else(|| {
                LlmError::Provider("MockLlmClient: no more canned responses".into())
            })?;

        let input_chars: usize = request.messages.iter().map(|m| m.content.len()).sum();
        let input_tokens = approx_tokens(input_chars);
        let output_tokens = approx_tokens(text.len());

        Ok(CompletionResponse {
            text,
            input_tokens,
            output_tokens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{Message, Role};

    fn req(text: &str) -> CompletionRequest {
        CompletionRequest {
            model: "test-model".into(),
            system: None,
            messages: vec![Message {
                role: Role::User,
                content: text.into(),
            }],
            max_tokens: 100,
        }
    }

    #[tokio::test]
    async fn returns_canned_responses_in_order() {
        let client = MockLlmClient::new(vec!["first".into(), "second".into()]);
        let r1 = client.complete(req("a")).await.unwrap();
        let r2 = client.complete(req("b")).await.unwrap();
        assert_eq!(r1.text, "first");
        assert_eq!(r2.text, "second");
    }

    #[tokio::test]
    async fn errors_when_responses_exhausted() {
        let client = MockLlmClient::with_response("only one");
        client.complete(req("a")).await.unwrap();
        let err = client.complete(req("b")).await.unwrap_err();
        assert!(matches!(err, LlmError::Provider(_)));
    }

    #[tokio::test]
    async fn records_received_requests() {
        let client = MockLlmClient::new(vec!["x".into(), "y".into()]);
        client.complete(req("first prompt")).await.unwrap();
        client.complete(req("second prompt")).await.unwrap();

        assert_eq!(client.call_count(), 2);
        let all = client.all_requests();
        assert_eq!(all[0].messages[0].content, "first prompt");
        assert_eq!(all[1].messages[0].content, "second prompt");

        let last = client.last_request().unwrap();
        assert_eq!(last.messages[0].content, "second prompt");
    }

    #[tokio::test]
    async fn token_counts_are_nonzero_approximations() {
        let client = MockLlmClient::with_response("a moderate-length response");
        let resp = client
            .complete(req("a fairly long input prompt"))
            .await
            .unwrap();
        // Rough — just assert the approximation produced something sensible.
        assert!(resp.input_tokens > 0);
        assert!(resp.output_tokens > 0);
    }
}
