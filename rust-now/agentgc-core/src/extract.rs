//! `extract()` — distill a single message into a durable `Memory` row.
//!
//! Input: a freeform message (one user turn, one tool result, one
//! observation). Output: a `Memory` row written to the user's storage
//! backend, or `None` if the message contained nothing worth remembering.
//!
//! The LLM acts as the extractor — given a "distill this to one fact"
//! system prompt, it either returns one declarative sentence or the
//! literal sentinel `SKIP`. Q1 lock applies: the LLM client is BYO and
//! AgentGC never holds credentials.

use crate::llm::{CompletionRequest, LlmClient, LlmError, Message, Role};
use crate::memory::Memory;
use crate::storage::{Storage, StorageError};

/// Errors `extract()` can return.
#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    /// The LLM client failed (transport, auth, provider).
    #[error("LLM error: {0}")]
    Llm(#[from] LlmError),

    /// Saving to the user's storage backend failed.
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),

    /// The LLM returned empty whitespace where text or `SKIP` was expected.
    #[error("LLM returned empty extraction")]
    Empty,
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, ExtractError>;

/// System prompt for extraction. The `SKIP` sentinel lets the model
/// declare "this message has nothing durable to remember" without us
/// having to do post-hoc heuristics on the output.
const SYSTEM_PROMPT: &str = r#"You are AgentGC's extractor.
Given a single message, distill it into ONE concise, durable fact about
the user, the agent's task, or a behavioral rule.

Output rules:
- One sentence, declarative, present tense.
- No preamble, no explanation, no quotes around the answer.
- If the message contains nothing worth remembering long-term (e.g.
  small talk, "ok", "thanks", filler), output exactly the literal
  string SKIP and nothing else.

Examples:
input:  "I prefer dark mode."
output: User prefers dark mode.

input:  "ok thanks"
output: SKIP

input:  "My birthday is March 12."
output: User's birthday is March 12.
"#;

/// The literal sentinel the extractor returns for non-durable content.
const SKIP_SENTINEL: &str = "SKIP";

/// Extract one durable fact from `message`, save it to storage, return it.
///
/// Returns `Ok(None)` when the LLM judged the message non-durable
/// (returned `SKIP`). Returns `Ok(Some(memory))` when a memory was
/// extracted and saved.
pub async fn extract<S: Storage, L: LlmClient>(
    storage: &S,
    llm: &L,
    model: &str,
    scope: &str,
    message: &str,
) -> Result<Option<Memory>> {
    let response = llm
        .complete(CompletionRequest {
            model: model.to_string(),
            system: Some(SYSTEM_PROMPT.to_string()),
            messages: vec![Message {
                role: Role::User,
                content: message.to_string(),
            }],
            max_tokens: 256,
        })
        .await?;

    let text = response.text.trim();
    if text.is_empty() {
        return Err(ExtractError::Empty);
    }
    if text == SKIP_SENTINEL {
        return Ok(None);
    }

    let memory = Memory::new(scope, text);
    storage.save(memory.clone()).await?;
    Ok(Some(memory))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::MockLlmClient;
    use crate::memory::Query;
    use crate::storage::InMemoryStorage;

    #[tokio::test]
    async fn extracts_durable_fact_and_saves_to_storage() {
        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::with_response("User prefers dark mode.");

        let result = extract(
            &storage,
            &llm,
            "test-model",
            "user:alice",
            "I prefer dark mode",
        )
        .await
        .unwrap();

        let memory = result.expect("should return Some(Memory)");
        assert_eq!(memory.scope, "user:alice");
        assert_eq!(memory.content, "User prefers dark mode.");

        // Verify the memory was actually persisted.
        let stored = storage
            .query(&Query::for_scope("user:alice"))
            .await
            .unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].content, "User prefers dark mode.");
    }

    #[tokio::test]
    async fn skip_sentinel_returns_none_and_writes_nothing() {
        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::with_response("SKIP");

        let result = extract(&storage, &llm, "test-model", "user:bob", "ok thanks")
            .await
            .unwrap();
        assert!(result.is_none());

        let stored = storage.query(&Query::for_scope("user:bob")).await.unwrap();
        assert!(stored.is_empty(), "SKIP must not write a memory to storage");
    }

    #[tokio::test]
    async fn whitespace_only_response_returns_empty_error() {
        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::with_response("   \n  ");

        let err = extract(&storage, &llm, "m", "u", "msg").await.unwrap_err();
        assert!(matches!(err, ExtractError::Empty));
    }

    #[tokio::test]
    async fn trims_whitespace_from_llm_response() {
        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::with_response("\n  User likes pizza.  \n");

        let memory = extract(&storage, &llm, "m", "u", "I like pizza")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(memory.content, "User likes pizza.");
    }

    #[tokio::test]
    async fn llm_failure_propagates() {
        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::new(vec![]); // empty queue → first call errors

        let err = extract(&storage, &llm, "m", "u", "msg").await.unwrap_err();
        assert!(matches!(err, ExtractError::Llm(_)));
    }

    #[tokio::test]
    async fn request_includes_message_and_system_prompt() {
        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::with_response("User likes blue.");

        extract(&storage, &llm, "test-model", "u", "blue is the best color")
            .await
            .unwrap();

        let req = llm.last_request().unwrap();
        assert_eq!(req.model, "test-model");
        assert!(
            req.system
                .as_deref()
                .unwrap()
                .contains("AgentGC's extractor"),
            "system prompt must establish the extractor role"
        );
        assert!(
            req.system.as_deref().unwrap().contains("SKIP"),
            "system prompt must document the SKIP sentinel"
        );
        assert_eq!(req.messages[0].content, "blue is the best color");
    }
}
