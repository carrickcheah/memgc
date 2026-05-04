//! BM25 lexical scoring + Mem0's query-length-adaptive sigmoid.
//!
//! M8b-D ships these as standalone helpers because M8b-E's hybrid
//! recall needs to combine a vector cosine score with a lexical score
//! on the same scale. Raw BM25 returns a non-negative real with no
//! upper bound; the sigmoid maps it to `(0, 1)` so the
//! `0.6·cosine + 0.4·sigmoid(bm25)` weighting in M8b-E is meaningful.
//!
//! ## Why borrow Mem0's sigmoid bands instead of a plain sigmoid?
//!
//! BM25 totals scale with query length: a one-token query maxes out
//! around the per-term IDF, while a ten-token query can stack a dozen
//! terms before saturating. A single `(midpoint, steepness)` would
//! either crush long-query scores (most never reach the midpoint) or
//! inflate short-query scores (every match looks great). Mem0's
//! `utils/scoring.py:16-40` solves this with five bands keyed off the
//! token count — short queries get a low midpoint, long queries get a
//! high one. We borrow the bands verbatim.
//!
//! ## What this module does NOT do
//!
//! - **Stemming** — Porter / Snowball stemmers are out of scope for M8b.
//!   Tokens are lower-cased and split on non-alphanumeric runs; that's it.
//! - **Stop-word filtering** — same reason. The BM25 IDF already
//!   down-weights ubiquitous tokens (a high-`df` term contributes
//!   close to zero), so an explicit stop list is mostly redundant for
//!   the corpora AgentGC sees.

use crate::memory::Memory;
use std::collections::HashMap;

/// Default BM25 term-frequency saturation parameter. Standard Okapi
/// value; `1.2..=2.0` is the typical tuning band, with 1.5 a robust
/// midpoint that doesn't penalize repeated terms too aggressively
/// while still preventing pathological "this doc says BLUE 50 times"
/// inflation.
pub const DEFAULT_K1: f64 = 1.5;

/// Default BM25 length-normalization parameter. Standard Okapi value;
/// 0 = no normalization, 1 = full normalization, 0.75 is the canonical
/// compromise that penalizes long docs a little but not catastrophically.
pub const DEFAULT_B: f64 = 0.75;

/// Tokenize a string for BM25. Lower-cases, splits on non-alphanumeric
/// runs, drops empty tokens.
///
/// Deliberately simple: BM25's relevance signal is "do query terms
/// appear in this doc, weighted by rarity and document length", not
/// "are these tokens grammatically related." For richer normalization,
/// callers can preprocess `Memory::content` and store the result —
/// nothing in the BM25 contract demands raw text.
pub fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Aggregated statistics over a corpus of memories. Computed once per
/// retrieval pass via [`CorpusStats::from_memories`] and shared across
/// every per-document score call.
#[derive(Debug, Clone)]
pub struct CorpusStats {
    /// Total number of documents in the corpus (`N` in the BM25 paper).
    pub doc_count: usize,
    /// Average document length in tokens (`avgdl`).
    pub avg_doc_length: f64,
    /// Document frequency for each term — how many distinct docs the
    /// term appears in (`df(t)`). Lookups against this map are the
    /// hot path of the BM25 score, so a `HashMap` is the right
    /// structure even for small corpora.
    pub doc_freq: HashMap<String, usize>,
}

impl CorpusStats {
    /// Build corpus statistics from a slice of memories. `doc_count`
    /// counts every input row; `avg_doc_length` is the mean token
    /// count over rows; `doc_freq` counts distinct documents per term.
    ///
    /// Empty input produces a stats object with `doc_count = 0` and
    /// `avg_doc_length = 0.0`. Scoring against such a corpus returns
    /// 0 for every query — the right thing.
    pub fn from_memories(memories: &[Memory]) -> Self {
        let doc_count = memories.len();
        let mut total_length: usize = 0;
        let mut doc_freq: HashMap<String, usize> = HashMap::new();

        for memory in memories {
            let tokens = tokenize(&memory.content);
            total_length += tokens.len();

            // Distinct terms per document — `df(t)` counts docs, not
            // term occurrences. Use a HashSet to dedupe within one doc.
            let mut seen: std::collections::HashSet<String> =
                std::collections::HashSet::with_capacity(tokens.len());
            for tok in tokens {
                if seen.insert(tok.clone()) {
                    *doc_freq.entry(tok).or_insert(0) += 1;
                }
            }
        }

        let avg_doc_length = if doc_count == 0 {
            0.0
        } else {
            total_length as f64 / doc_count as f64
        };

        Self {
            doc_count,
            avg_doc_length,
            doc_freq,
        }
    }
}

/// BM25 scorer. Configurable via `k1` and `b`; defaults match standard
/// Okapi BM25.
#[derive(Debug, Clone, Copy)]
pub struct Bm25Scorer {
    /// Term-frequency saturation parameter. See [`DEFAULT_K1`].
    pub k1: f64,
    /// Length-normalization parameter. See [`DEFAULT_B`].
    pub b: f64,
}

impl Default for Bm25Scorer {
    fn default() -> Self {
        Self {
            k1: DEFAULT_K1,
            b: DEFAULT_B,
        }
    }
}

impl Bm25Scorer {
    /// Score a single document against a tokenized query.
    ///
    /// The formula is standard Okapi BM25 with the IDF using the
    /// "+1 inside the log" form that keeps every term contribution
    /// non-negative (avoids the negative-IDF anomaly when `df > N/2`).
    ///
    /// ```text
    /// score(q, d) = Σ_{t ∈ q} idf(t) · tf_norm(t, d)
    ///
    /// idf(t)        = ln(1 + (N − df(t) + 0.5) / (df(t) + 0.5))
    /// tf_norm(t, d) = tf(t, d) · (k1 + 1)
    ///                 / (tf(t, d) + k1 · (1 − b + b · |d| / avgdl))
    /// ```
    ///
    /// Repeated query tokens are honored — passing `["blue", "blue"]`
    /// counts the term twice. Callers who want unique terms should
    /// dedupe before calling.
    pub fn score(&self, query_tokens: &[&str], doc: &Memory, corpus_stats: &CorpusStats) -> f64 {
        if query_tokens.is_empty() || corpus_stats.doc_count == 0 {
            return 0.0;
        }

        let doc_tokens = tokenize(&doc.content);
        let doc_len = doc_tokens.len() as f64;
        // Counting how many times each term appears in *this doc*. A
        // small HashMap is the right tradeoff: docs are typically a
        // few hundred tokens, queries are a few; building this once
        // and looking up per query term beats re-scanning the doc per
        // term.
        let mut tf: HashMap<&str, usize> = HashMap::with_capacity(doc_tokens.len());
        for tok in &doc_tokens {
            *tf.entry(tok.as_str()).or_insert(0) += 1;
        }

        let n = corpus_stats.doc_count as f64;
        let avgdl = corpus_stats.avg_doc_length.max(1e-9);

        let mut score = 0.0;
        for term in query_tokens {
            let lower;
            // Match the casing used in tf and doc_freq (both lowercased).
            let key: &str = if term.bytes().any(|b| b.is_ascii_uppercase()) {
                lower = term.to_lowercase();
                &lower
            } else {
                term
            };

            let tf_t = *tf.get(key).unwrap_or(&0) as f64;
            if tf_t == 0.0 {
                continue;
            }
            let df_t = *corpus_stats.doc_freq.get(key).unwrap_or(&0) as f64;
            // The "+1 inside the ln" Okapi variant keeps idf >= 0 even
            // when df > N/2, which matters for tiny corpora where a
            // common term might appear in most rows.
            let idf = (1.0 + (n - df_t + 0.5) / (df_t + 0.5)).ln();
            let tf_norm = tf_t * (self.k1 + 1.0)
                / (tf_t + self.k1 * (1.0 - self.b + self.b * doc_len / avgdl));
            score += idf * tf_norm;
        }
        score
    }
}

/// Query-length-adaptive sigmoid normalization.
///
/// Borrowed verbatim from Mem0 `utils/scoring.py:16-40`. Different
/// `(midpoint, steepness)` per query token bucket prevents short
/// queries from getting inflated BM25 scores relative to long ones.
///
/// Output is in `[0, 1]` and always finite — mathematically `(0, 1)`,
/// but `f64` precision saturates at extreme inputs (a score
/// ≫ midpoint produces exactly 1.0). M8b-E's weighting
/// `0.6·cosine + 0.4·sigmoid` therefore tolerates the closed
/// interval rather than relying on the open one.
pub fn bm25_sigmoid(score: f64, query_tokens: usize) -> f64 {
    let (midpoint, steepness) = match query_tokens {
        0..=3 => (3.0, 1.0),
        4..=6 => (5.0, 0.8),
        7..=9 => (7.0, 0.6),
        10..=15 => (9.0, 0.5),
        _ => (12.0, 0.4),
    };
    1.0 / (1.0 + (-steepness * (score - midpoint)).exp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Memory;

    /// Helper: build a memory whose content is `text` and ignore
    /// everything else. Useful for tests that only care about BM25.
    fn doc(text: &str) -> Memory {
        Memory::new("test", text)
    }

    #[test]
    fn tokenize_lowercases_and_splits_on_punctuation() {
        let tokens = tokenize("Blue Cars, blue PASTA!");
        assert_eq!(tokens, vec!["blue", "cars", "blue", "pasta"]);
    }

    #[test]
    fn tokenize_drops_empties_around_runs_of_punctuation() {
        let tokens = tokenize("hello,,,world!!!");
        assert_eq!(tokens, vec!["hello", "world"]);
    }

    #[test]
    fn tokenize_handles_empty_and_whitespace_only() {
        assert!(tokenize("").is_empty());
        assert!(tokenize("   \t\n  ").is_empty());
    }

    #[test]
    fn corpus_stats_compute_avg_doc_length_and_doc_freq() {
        let docs = [
            doc("blue car"),                // 2 tokens, terms: blue, car
            doc("blue pasta is delicious"), // 4 tokens, terms: blue, pasta, is, delicious
            doc("red car"),                 // 2 tokens, terms: red, car
        ];
        let stats = CorpusStats::from_memories(&docs);
        assert_eq!(stats.doc_count, 3);
        // (2 + 4 + 2) / 3 = 8/3.
        assert!((stats.avg_doc_length - 8.0 / 3.0).abs() < 1e-9);
        // "blue" appears in 2 distinct docs.
        assert_eq!(stats.doc_freq.get("blue"), Some(&2));
        assert_eq!(stats.doc_freq.get("car"), Some(&2));
        assert_eq!(stats.doc_freq.get("pasta"), Some(&1));
        assert_eq!(stats.doc_freq.get("missing"), None);
    }

    #[test]
    fn corpus_stats_dedup_within_doc() {
        // A single doc with the same term repeated must contribute 1
        // to `df(t)`, not 5. This is the test that guards against the
        // "I forgot to dedupe within a doc" bug — without the HashSet
        // we'd over-count and the IDF would collapse.
        let docs = [doc("blue blue blue blue blue")];
        let stats = CorpusStats::from_memories(&docs);
        assert_eq!(stats.doc_freq.get("blue"), Some(&1));
    }

    #[test]
    fn bm25_score_ranks_unique_term_above_common_term() {
        // Five-doc corpus: four mention "the", one mentions "azure".
        // A query for "azure" should score the unique-term doc much
        // higher than any "the" doc.
        let docs = [
            doc("the cat sat on the mat"),
            doc("the dog ran fast"),
            doc("the rain in spain"),
            doc("the wind blew hard"),
            doc("azure sky overhead"),
        ];
        let stats = CorpusStats::from_memories(&docs);
        let scorer = Bm25Scorer::default();

        let azure_score = scorer.score(&["azure"], &docs[4], &stats);
        // Score against a doc that doesn't contain "azure" must be 0.
        let zero_score = scorer.score(&["azure"], &docs[0], &stats);
        assert!(
            azure_score > 0.0,
            "doc with the unique term must score positive"
        );
        assert_eq!(zero_score, 0.0);

        // "the" has df=4 of N=5, so its IDF is small; even the doc
        // with the most "the"s should score below the azure match.
        let the_score = scorer.score(&["the"], &docs[0], &stats);
        assert!(
            azure_score > the_score,
            "rare term ({azure_score}) must beat common term ({the_score})"
        );
    }

    #[test]
    fn bm25_score_matches_oracle_on_5_doc_corpus() {
        // Manual oracle: hand-compute Okapi BM25 for a tiny corpus and
        // assert the implementation matches. Picks numbers that survive
        // both the IDF and length-norm steps so a typo in either gets
        // caught.
        //
        // Corpus:
        //   d0: "blue car"          (2 tokens)
        //   d1: "blue pasta"        (2 tokens)
        //   d2: "red car"           (2 tokens)
        //   d3: "blue blue ocean"   (3 tokens) — repeated term
        //   d4: "yellow"            (1 token)
        //
        // avgdl = (2+2+2+3+1)/5 = 2.0
        // df(blue) = 3 → idf = ln(1 + (5-3+0.5)/(3+0.5)) = ln(1 + 2.5/3.5)
        //                                                 = ln(1.7142857) ≈ 0.5389965
        let docs = [
            doc("blue car"),
            doc("blue pasta"),
            doc("red car"),
            doc("blue blue ocean"),
            doc("yellow"),
        ];
        let stats = CorpusStats::from_memories(&docs);
        let scorer = Bm25Scorer { k1: 1.5, b: 0.75 };

        // Oracle for query "blue" against d3 ("blue blue ocean", 3 tokens):
        //   tf = 2, doc_len = 3, avgdl = 2.0, k1 = 1.5, b = 0.75
        //   denom_norm = 1 - 0.75 + 0.75 * 3/2 = 0.25 + 1.125 = 1.375
        //   tf_norm = 2 * (1.5+1) / (2 + 1.5 * 1.375) = 5 / (2 + 2.0625) = 5/4.0625
        //           ≈ 1.2307692
        //   idf      ≈ 0.5389965
        //   score ≈ 1.2307692 * 0.5389965 ≈ 0.6633803
        let actual = scorer.score(&["blue"], &docs[3], &stats);
        let expected = 0.663_380;
        assert!(
            (actual - expected).abs() < 1e-3,
            "BM25 oracle: expected {expected}, got {actual}"
        );

        // Oracle for query "blue car" against d0 ("blue car", 2 tokens):
        //   doc_len = 2 = avgdl, so length-norm cancels: denom_norm = 1.0
        //   For each term: tf=1, denom = 1 + 1.5*1 = 2.5, tf_norm = 1*2.5/2.5 = 1.0
        //   idf(blue) ≈ 0.5389965
        //   df(car) = 2 → idf(car) = ln(1 + (5-2+0.5)/(2+0.5)) = ln(1 + 1.4) ≈ 0.8754687
        //   score ≈ 0.5389965 + 0.8754687 ≈ 1.414465
        let actual = scorer.score(&["blue", "car"], &docs[0], &stats);
        let expected = 1.414_465;
        assert!(
            (actual - expected).abs() < 1e-3,
            "BM25 oracle: expected {expected}, got {actual}"
        );
    }

    #[test]
    fn bm25_score_is_zero_for_empty_query_or_corpus() {
        let docs = [doc("anything")];
        let stats = CorpusStats::from_memories(&docs);
        let scorer = Bm25Scorer::default();
        assert_eq!(scorer.score(&[], &docs[0], &stats), 0.0);

        let empty_stats = CorpusStats::from_memories(&[]);
        let dummy = doc("anything");
        assert_eq!(scorer.score(&["x"], &dummy, &empty_stats), 0.0);
    }

    #[test]
    fn bm25_score_handles_uppercase_query_tokens() {
        // The corpus is lowercased at index time. A query with mixed
        // case must still match — otherwise downstream callers have
        // to remember to lowercase, which they will forget.
        let docs = [doc("Blue Cars")];
        let stats = CorpusStats::from_memories(&docs);
        let scorer = Bm25Scorer::default();
        let s = scorer.score(&["BLUE"], &docs[0], &stats);
        assert!(s > 0.0, "uppercase query token must match lowercased doc");
    }

    // The five sigmoid-band tests below exercise each branch of the
    // match arm in `bm25_sigmoid`. Boundary picks (3, 4, 6, 7, 9, 10,
    // 15, 16) ensure neighbouring bands are reached so a typo in any
    // arm boundary fails a test.

    #[test]
    fn sigmoid_band_short_query_3_tokens() {
        // Bucket 0..=3 → (midpoint=3.0, steepness=1.0).
        // At the midpoint, sigmoid(0) = 0.5.
        assert!((bm25_sigmoid(3.0, 3) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn sigmoid_band_medium_query_4_to_6_tokens() {
        // Bucket 4..=6 → (midpoint=5.0, steepness=0.8). Score = midpoint
        // → sigmoid = 0.5 again, regardless of band.
        for tokens in 4..=6 {
            assert!((bm25_sigmoid(5.0, tokens) - 0.5).abs() < 1e-9);
        }
    }

    #[test]
    fn sigmoid_band_longer_query_7_to_9_tokens() {
        // Bucket 7..=9 → (midpoint=7.0, steepness=0.6).
        for tokens in 7..=9 {
            assert!((bm25_sigmoid(7.0, tokens) - 0.5).abs() < 1e-9);
        }
    }

    #[test]
    fn sigmoid_band_long_query_10_to_15_tokens() {
        // Bucket 10..=15 → (midpoint=9.0, steepness=0.5).
        for tokens in 10..=15 {
            assert!((bm25_sigmoid(9.0, tokens) - 0.5).abs() < 1e-9);
        }
    }

    #[test]
    fn sigmoid_band_very_long_query_16_plus_tokens() {
        // Bucket _ → (midpoint=12.0, steepness=0.4).
        assert!((bm25_sigmoid(12.0, 16) - 0.5).abs() < 1e-9);
        assert!((bm25_sigmoid(12.0, 100) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn sigmoid_output_always_in_closed_unit_interval() {
        // Sigmoid is mathematically (0, 1), but f64 precision saturates
        // at extreme inputs (`exp(-47)` rounds to 0, so a very large
        // score produces exactly 1.0). The contract a caller can rely
        // on is `[0, 1]` and finite — never NaN, never negative, never
        // > 1. Sample a wide grid that hits every band.
        for tokens in [0_usize, 3, 5, 8, 12, 50] {
            for score in [-100.0_f64, 0.0, 1.0, 5.0, 10.0, 50.0, 1e6] {
                let v = bm25_sigmoid(score, tokens);
                assert!(
                    (0.0..=1.0).contains(&v) && v.is_finite(),
                    "sigmoid({score}, {tokens}) = {v} fell outside [0, 1]"
                );
            }
        }
    }

    #[test]
    fn sigmoid_is_monotonic_within_a_band() {
        // For a fixed band, the sigmoid must be strictly increasing
        // in `score`. This is the property that keeps relative
        // ordering stable after normalization (a higher BM25 stays
        // higher after the sigmoid).
        let tokens = 5; // bucket 4..=6
        let mut prev = bm25_sigmoid(-10.0, tokens);
        for s in [-5.0, -1.0, 0.0, 1.0, 5.0, 10.0, 50.0] {
            let v = bm25_sigmoid(s, tokens);
            assert!(v > prev, "sigmoid not monotonic at score={s}");
            prev = v;
        }
    }
}
