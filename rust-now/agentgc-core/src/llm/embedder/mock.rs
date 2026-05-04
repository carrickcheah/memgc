//! In-process mock embedder for tests.
//!
//! Returns canned embedding vectors in FIFO order. Mirrors the
//! `MockLlmClient` pattern — no HTTP, deterministic, contract-test
//! friendly.

use super::{EmbedError, Embedder, Result};
use std::sync::Mutex;

/// Mock embedder that returns canned `Vec<f32>` responses in FIFO
/// order. If the queue is exhausted, [`Embedder::embed`] returns
/// [`EmbedError::Provider`] with `"mock: queue exhausted"` so tests
/// see a deterministic error instead of hanging.
pub struct MockEmbedder {
    queue: Mutex<Vec<Vec<f32>>>,
    dimensions: usize,
}

impl MockEmbedder {
    /// Construct with the FIFO of vectors to return. The order matches
    /// the order of texts the caller will request — so for a 3-text
    /// batch, push 3 vectors.
    pub fn new(queue: Vec<Vec<f32>>, dimensions: usize) -> Self {
        // Reverse so we can `pop()` the front in FIFO order without
        // shifting the whole vec on each call.
        let mut q = queue;
        q.reverse();
        Self {
            queue: Mutex::new(q),
            dimensions,
        }
    }

    /// Convenience for tests that only need one fixed response.
    pub fn with_response(vector: Vec<f32>) -> Self {
        let dim = vector.len();
        Self::new(vec![vector], dim)
    }
}

impl Embedder for MockEmbedder {
    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let mut queue = self
            .queue
            .lock()
            .map_err(|e| EmbedError::Provider(format!("mock: lock poisoned: {e}")))?;
        let mut out = Vec::with_capacity(texts.len());
        for _ in &texts {
            match queue.pop() {
                Some(v) => out.push(v),
                None => return Err(EmbedError::Provider("mock: queue exhausted".into())),
            }
        }
        Ok(out)
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn returns_canned_responses_in_fifo_order() {
        let emb = MockEmbedder::new(vec![vec![1.0, 0.0], vec![0.0, 1.0], vec![1.0, 1.0]], 2);
        let out = emb
            .embed(vec!["a".into(), "b".into(), "c".into()])
            .await
            .unwrap();
        assert_eq!(out[0], vec![1.0, 0.0]);
        assert_eq!(out[1], vec![0.0, 1.0]);
        assert_eq!(out[2], vec![1.0, 1.0]);
    }

    #[tokio::test]
    async fn empty_input_returns_empty_no_pop() {
        let emb = MockEmbedder::new(vec![vec![1.0]], 1);
        let out = emb.embed(Vec::new()).await.unwrap();
        assert!(out.is_empty());
        // Queue stays full — empty input must not consume.
        let out2 = emb.embed(vec!["x".into()]).await.unwrap();
        assert_eq!(out2, vec![vec![1.0]]);
    }

    #[tokio::test]
    async fn exhausted_queue_returns_provider_error() {
        let emb = MockEmbedder::new(Vec::new(), 4);
        let err = emb.embed(vec!["x".into()]).await.unwrap_err();
        assert!(matches!(err, EmbedError::Provider(_)));
    }
}
