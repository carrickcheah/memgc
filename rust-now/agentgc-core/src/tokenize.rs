//! Token counting (Q3 lock: `tiktoken-rs`).
//!
//! The 50k governor cap is enforced on **input payload tokens**, not
//! LLM-billed tokens. We need approximate counts that are stable across
//! providers — `tiktoken-rs` with the `cl100k_base` encoding is accurate
//! for OpenAI/Claude-ish text and within ±15% for other models, which is
//! plenty for a governor that just enforces a hard upper limit.
//!
//! Public docs phrase this as "standard byte-pair-encoding token
//! counting" so we don't accidentally market our cap as OpenAI-tied.

use std::sync::OnceLock;
use tiktoken_rs::{CoreBPE, cl100k_base};

/// One global encoder, lazily initialized. tiktoken-rs encoders are
/// thread-safe (`Send + Sync`) and re-creating them is expensive — caching
/// matters because the governor calls this function on every operation.
fn encoder() -> &'static CoreBPE {
    static ENCODER: OnceLock<CoreBPE> = OnceLock::new();
    ENCODER.get_or_init(|| cl100k_base().expect("cl100k_base BPE table is bundled"))
}

/// Approximate token count for `text` using the cl100k_base BPE encoding.
///
/// Accurate for OpenAI/Anthropic-style English. ±15% drift for other
/// providers is well within governor tolerance — we just need to know
/// "below 50k" vs "above 50k", not exact billing.
pub fn count_tokens(text: &str) -> usize {
    encoder().encode_with_special_tokens(text).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_string_is_zero_tokens() {
        assert_eq!(count_tokens(""), 0);
    }

    #[test]
    fn short_english_is_a_few_tokens() {
        // "hello world" is 2 tokens in cl100k_base.
        let n = count_tokens("hello world");
        assert!(
            (1..=5).contains(&n),
            "expected ~2 tokens for 'hello world', got {n}"
        );
    }

    #[test]
    fn repeated_calls_use_cached_encoder() {
        // Just exercise the OnceLock cache path. If the cache were broken,
        // this would still work but slowly. We can't easily measure
        // cached-vs-fresh here without timing assertions, so we rely on the
        // OnceLock semantic instead.
        for _ in 0..100 {
            let _ = count_tokens("the quick brown fox");
        }
    }

    #[test]
    fn long_text_scales_with_length() {
        let short = count_tokens("hello");
        let long = count_tokens(&"hello ".repeat(1000));
        assert!(long > short * 100, "expected linear-ish scaling");
    }

    #[test]
    fn chars_per_token_is_reasonable_for_english() {
        // English text averages ~3-4 chars per token. Sanity-check.
        let text = "The quick brown fox jumps over the lazy dog. \
                    Pack my box with five dozen liquor jugs.";
        let n = count_tokens(text);
        let chars = text.chars().count();
        let cpt = chars as f64 / n as f64;
        assert!(
            (2.0..=6.0).contains(&cpt),
            "chars/token = {cpt} for English; expected 2..=6"
        );
    }
}
