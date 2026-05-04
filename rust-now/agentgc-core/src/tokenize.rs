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

use std::borrow::Cow;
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

/// Middle-truncate `text` to roughly fit `(head_ratio + tail_ratio) ·
/// max_tokens` tokens. Keeps the first `head_ratio` tokens and the
/// last `tail_ratio` tokens; the dropped middle is replaced with a
/// human-readable marker. Borrowed verbatim shape from Letta's
/// `middle_truncate_text` (M8a phase 2).
///
/// Returns `Cow::Borrowed` when `text` is already at or below
/// `max_tokens` — no allocation on the hot path.
///
/// The marker takes ~20 tokens itself; we intentionally don't budget
/// for it because the head + tail ratios sum to less than 1.0
/// (defaults `0.30 + 0.30 = 0.60`), leaving plenty of headroom.
pub fn truncate_to_token_budget(
    text: &str,
    max_tokens: usize,
    head_ratio: f64,
    tail_ratio: f64,
) -> Cow<'_, str> {
    let enc = encoder();
    let tokens = enc.encode_with_special_tokens(text);
    if tokens.len() <= max_tokens {
        return Cow::Borrowed(text);
    }

    let head_n = ((max_tokens as f64 * head_ratio) as usize).min(tokens.len());
    let tail_n = ((max_tokens as f64 * tail_ratio) as usize).min(tokens.len() - head_n);
    let dropped = tokens.len() - head_n - tail_n;

    // tiktoken-rs's decode validates UTF-8 and returns Err when a token
    // slice boundary lands mid-codepoint — common for CJK and emoji
    // text where one source character spans 2-4 BPE tokens. Naive
    // unwrap_or_default() silently returns "" and the LLM sees only
    // the marker. Walk inward up to 4 tokens (max codepoint width)
    // until decode succeeds.
    let head_text = decode_at_boundary(enc, &tokens[..head_n], TruncSide::Head);
    let tail_text = decode_at_boundary(enc, &tokens[tokens.len() - tail_n..], TruncSide::Tail);

    Cow::Owned(format!(
        "{head_text}\n\n[... middle-truncated by AgentGC: {dropped} tokens dropped ...]\n\n{tail_text}"
    ))
}

#[derive(Clone, Copy)]
enum TruncSide {
    /// Head slice — shrink the trailing edge of the slice on retry.
    Head,
    /// Tail slice — shrink the leading edge of the slice on retry.
    Tail,
}

/// Decode a token slice that may land mid-codepoint at the *inner*
/// boundary of a head/tail slice. Drops up to 4 tokens (one full UTF-8
/// codepoint width) from the inner edge until decode succeeds. Returns
/// an empty string only if every retry fails — in practice unreachable
/// because every cl100k_base token is at least one byte and 4 tokens
/// span more bytes than any single codepoint.
fn decode_at_boundary(enc: &CoreBPE, tokens: &[u32], side: TruncSide) -> String {
    const MAX_TRIM: usize = 4;
    for trim in 0..=MAX_TRIM {
        let slice = match side {
            TruncSide::Head => {
                let end = tokens.len().saturating_sub(trim);
                &tokens[..end]
            }
            TruncSide::Tail => &tokens[trim.min(tokens.len())..],
        };
        if let Ok(text) = enc.decode(slice.to_vec()) {
            return text;
        }
    }
    String::new()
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
    fn truncate_under_budget_returns_borrowed() {
        // Sanity: text already small enough must pass through with no
        // allocation. The function returns Cow::Borrowed so the caller
        // doesn't pay for a string copy on the common path.
        let text = "hello world";
        let out = truncate_to_token_budget(text, 100, 0.30, 0.30);
        assert_eq!(&*out, text);
        assert!(matches!(out, Cow::Borrowed(_)));
    }

    #[test]
    fn truncate_over_budget_keeps_head_and_tail_with_marker() {
        // Build a text that's well above the budget, then verify:
        // - head text is preserved at the start
        // - tail text is preserved at the end
        // - the marker is spliced in the middle exactly once
        // - the result is materially smaller than the input
        let head_marker = "HEAD_NEEDLE_AAAA";
        let tail_marker = "TAIL_NEEDLE_ZZZZ";
        let middle = "padding word ".repeat(2000);
        let text = format!("{head_marker} {middle} {tail_marker}");

        let out = truncate_to_token_budget(&text, 200, 0.30, 0.30);

        assert!(out.contains(head_marker), "head must survive");
        assert!(out.contains(tail_marker), "tail must survive");
        assert_eq!(
            out.matches("middle-truncated by AgentGC").count(),
            1,
            "exactly one truncation marker"
        );
        assert!(
            count_tokens(&out) < count_tokens(&text),
            "output must be smaller than input"
        );
    }

    #[test]
    fn truncate_preserves_non_ascii_at_boundaries() {
        // Regression: M8a phase 2 originally used `decode(...).unwrap_or_default()`
        // which silently returned "" when a token slice boundary landed
        // mid-codepoint in multi-byte UTF-8 (CJK, emoji). The fix walks
        // inward up to 4 tokens until decode succeeds. This test fails
        // loudly if the boundary-walk regresses.
        let head_anchor = "HEAD_NEEDLE";
        let tail_anchor = "TAIL_NEEDLE";
        // Mix CJK + emoji + ASCII so tokens vary in byte width and
        // boundary slicing is non-trivial.
        let middle = "日本語 漢字 한국어 😀 🔥 ".repeat(2000);
        let text = format!("{head_anchor} {middle} {tail_anchor}");

        let out = truncate_to_token_budget(&text, 200, 0.30, 0.30);

        assert!(
            out.contains(head_anchor),
            "head anchor must survive non-ASCII boundary"
        );
        assert!(
            out.contains(tail_anchor),
            "tail anchor must survive non-ASCII boundary"
        );
        assert_eq!(
            out.matches("middle-truncated by AgentGC").count(),
            1,
            "exactly one truncation marker"
        );
        // The output must not be just the marker — that's the silent-
        // empty failure mode this test guards against.
        assert!(
            out.len() > 100,
            "output must contain real content, got len {}",
            out.len()
        );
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
