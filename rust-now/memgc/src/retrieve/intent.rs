//! Query intent classifier.
//!
//! Cheap regex-based detection of `temporal` / `entity` / `event` queries
//! so [`retrieve_hybrid`](super::retrieve_hybrid) can adjust its strategy
//! per query shape without an LLM round-trip. Borrowed from gbrain's
//! `intent.ts:11-108`; the regex set is the same with a few additions
//! (ISO dates, month-name + year, time-of-day) for LoCoMo-style temporal
//! questions ("When did Jon lose his job?", "What happened on 19 January
//! 2023?").
//!
//! ## Usage
//!
//! ```ignore
//! use crate::retrieve::intent::{QueryIntent, classify};
//! match classify("when did Jon lose his job?") {
//!     QueryIntent::Temporal => /* prefer lexical channel, larger pool */,
//!     QueryIntent::Entity   => /* normal hybrid */,
//!     QueryIntent::Event    => /* normal hybrid */,
//!     QueryIntent::General  => /* normal hybrid */,
//! }
//! ```

use regex::Regex;
use std::sync::LazyLock;

/// What sort of question the user is asking. Inferred from regex
/// patterns over the raw query text — no LLM call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryIntent {
    /// "when", relative dates ("yesterday", "last week"), absolute dates,
    /// times of day. Temporal queries benefit from a larger candidate
    /// pool and a smaller cosine re-rank weight (exact date strings are
    /// what BM25 picks up; semantic neighbours are noise).
    Temporal,
    /// "who", "whose", "which person". Entity queries lean on the cosine
    /// channel (semantic neighbours of a name/role).
    Entity,
    /// "what happened", "which event". Event queries behave like
    /// `General` but reserved for future per-intent tuning.
    Event,
    /// Anything else.
    General,
}

static TEMPORAL_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // Direct interrogative.
        r"(?i)\bwhen\b",
        // Relative time phrases.
        r"(?i)\b(yesterday|today|tomorrow|tonight)\b",
        r"(?i)\b(last|next|previous|this)\s+(week|month|year|day|night|morning|afternoon|evening|time|meeting|call)\b",
        r"(?i)\b(\d+)\s+(day|week|month|year)s?\s+ago\b",
        // ISO and slash-delimited dates.
        r"\b\d{4}-\d{2}-\d{2}\b",
        r"\b\d{4}[/]\d{2}\b",
        r"\b\d{1,2}[/-]\d{1,2}[/-]\d{2,4}\b",
        // "19 January 2023", "January 2023".
        r"(?i)\b\d{1,2}\s+(january|february|march|april|may|june|july|august|september|october|november|december)(\s+\d{4})?\b",
        r"(?i)\b(january|february|march|april|may|june|july|august|september|october|november|december)\s+\d{4}\b",
        // Time-of-day.
        r"(?i)\b\d{1,2}:\d{2}\s*(am|pm)?\b",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("temporal regex must compile"))
    .collect()
});

static ENTITY_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)\b(who|whom|whose)\b",
        r"(?i)\bwhich\s+(person|people|individual|user|name|employee|colleague)\b",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("entity regex must compile"))
    .collect()
});

static EVENT_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)\bwhat\s+happened\b",
        r"(?i)\bwhich\s+(event|incident|happen|happening)\b",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("event regex must compile"))
    .collect()
});

/// Classify a query into one of [`QueryIntent`]'s variants.
///
/// Resolution order: temporal first (date-specificity is the strongest
/// signal — "who attended on January 19?" is temporal first, entity
/// second), then entity, then event, then general.
pub fn classify(query: &str) -> QueryIntent {
    if TEMPORAL_PATTERNS.iter().any(|r| r.is_match(query)) {
        return QueryIntent::Temporal;
    }
    if ENTITY_PATTERNS.iter().any(|r| r.is_match(query)) {
        return QueryIntent::Entity;
    }
    if EVENT_PATTERNS.iter().any(|r| r.is_match(query)) {
        return QueryIntent::Event;
    }
    QueryIntent::General
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporal_when_questions() {
        assert_eq!(
            classify("when did Jon lose his job?"),
            QueryIntent::Temporal
        );
        assert_eq!(classify("When was the meeting?"), QueryIntent::Temporal);
    }

    #[test]
    fn temporal_relative_phrases() {
        for q in [
            "what happened yesterday?",
            "tell me about last week",
            "the meeting next month",
            "tonight's dinner",
            "3 days ago",
        ] {
            assert_eq!(
                classify(q),
                QueryIntent::Temporal,
                "expected Temporal for: {q}"
            );
        }
    }

    #[test]
    fn temporal_absolute_dates() {
        for q in [
            "events on 2023-01-19",
            "what was on 19 January 2023",
            "January 2023 summary",
            "meeting at 15:30",
            "1/19/2023 deliverables",
        ] {
            assert_eq!(
                classify(q),
                QueryIntent::Temporal,
                "expected Temporal for: {q}"
            );
        }
    }

    #[test]
    fn entity_who_questions() {
        assert_eq!(classify("who attended?"), QueryIntent::Entity);
        assert_eq!(classify("Whose laptop is this?"), QueryIntent::Entity);
        assert_eq!(classify("which person bought the car"), QueryIntent::Entity);
    }

    #[test]
    fn event_questions() {
        assert_eq!(classify("what happened at the party"), QueryIntent::Event);
        assert_eq!(classify("which event did Alice attend"), QueryIntent::Event);
    }

    #[test]
    fn general_fallback() {
        for q in [
            "user prefers dark mode",
            "Caroline likes hiking",
            "the dog is brown",
            "",
        ] {
            assert_eq!(
                classify(q),
                QueryIntent::General,
                "expected General for: {q}"
            );
        }
    }

    #[test]
    fn temporal_wins_over_entity_when_both_match() {
        // Resolution order: temporal first. A query mixing date + person
        // is classified Temporal because the date constraint is the
        // tighter retrieval signal.
        assert_eq!(
            classify("who attended on 19 January 2023?"),
            QueryIntent::Temporal
        );
    }
}
