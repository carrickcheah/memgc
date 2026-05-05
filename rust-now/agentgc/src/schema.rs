//! YAML data model for the AgentGC memory snapshot.
//!
//! `AgentState` is the structured snapshot returned by `consolidate()`.
//! It is serialized to YAML when handed to the LLM, then discarded.
//! It is *never* persisted to storage — only `Memory` rows (defined in a
//! later milestone) are durable.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The full snapshot the LLM sees on the next reasoning step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentState {
    pub id: String,
    pub last_gc_timestamp: DateTime<Utc>,

    #[serde(default)]
    pub learned_rules: Vec<String>,

    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub active_task: Option<ActiveTask>,

    #[serde(default)]
    pub context_history: Vec<ContextEntry>,
}

/// What the agent is currently working on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveTask {
    pub intent: String,
    pub status: TaskStatus,

    #[serde(default)]
    pub current_artifacts: Vec<Artifact>,
}

/// Bounded vocabulary for `ActiveTask::status`.
///
/// Using an enum (instead of `String`) makes invalid statuses a loud
/// parse error instead of a silent downstream bug. We deliberately do *not*
/// use `#[serde(other)]` — LLM-emitted typos should fail at consolidate()
/// time so prompt-iteration in M3 catches them, not slip through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    AwaitingUserInput,
    InProgress,
    Complete,
    Failed,
}

/// A single artifact the agent has produced or is iterating on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub file: String,
    pub description: String,
}

/// A compressed past observation, with a relevance score that decays over time.
///
/// `Relevance` enforces the 0–10 spec at parse time. The governor drops
/// entries when relevance reaches 0 — that's a sentinel value, not just a
/// "low" value. Tests guarantee `relevance: 0` round-trips losslessly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextEntry {
    pub summary: String,
    pub relevance: Relevance,
}

/// A relevance score in the closed range `0..=10`, validated at parse time.
///
/// `0` is the GC-drop sentinel (the governor deletes entries when their
/// relevance hits 0). `10` is "maximally relevant". Values outside this
/// range fail to deserialize with a descriptive error — they do not
/// silently saturate or wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Relevance(u8);

impl Relevance {
    /// Highest valid relevance.
    pub const MAX: u8 = 10;

    /// Construct a `Relevance` if `v` is in `0..=10`, else `None`.
    pub fn new(v: u8) -> Option<Self> {
        if v <= Self::MAX { Some(Self(v)) } else { None }
    }

    /// The underlying numeric value.
    pub fn get(self) -> u8 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Relevance {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = u8::deserialize(d)?;
        Self::new(v)
            .ok_or_else(|| serde::de::Error::custom(format!("relevance must be 0..=10, got {v}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Canonical example anchored to PLAN.md / the master plan.
    /// The schema must round-trip this YAML losslessly.
    const MASTER_PLAN_YAML: &str = r#"
id: "main-loop-01"
last_gc_timestamp: "2026-05-04T08:00:00Z"
learned_rules:
  - "User prefers photorealistic, high-detail imagery (DSLR style)."
  - "Enforce safe, non-explicit generation policies when prompted for NSFW."
active_task:
  intent: "Modify existing image based on user feedback."
  status: "awaiting_user_input"
  current_artifacts:
    - file: "1777754529951-38aabe31.png"
      description: "Fictional adult blonde pop singer in bikini on grass."
context_history:
  - summary: "Generated multiple golden retriever puppy images adjusting lighting and composition."
    relevance: 4
  - summary: "Rejected requests for exact celebrity likeness and nudity; negotiated safe bikini alternative."
    relevance: 9
"#;

    #[test]
    fn parses_master_plan_example() {
        let state: AgentState = serde_yml::from_str(MASTER_PLAN_YAML).unwrap();

        assert_eq!(state.id, "main-loop-01");
        assert_eq!(state.learned_rules.len(), 2);
        assert!(state.learned_rules[0].contains("photorealistic"));

        let task = state.active_task.as_ref().unwrap();
        assert_eq!(task.status, TaskStatus::AwaitingUserInput);
        assert_eq!(task.current_artifacts.len(), 1);
        assert_eq!(task.current_artifacts[0].file, "1777754529951-38aabe31.png");

        assert_eq!(state.context_history.len(), 2);
        assert_eq!(state.context_history[0].relevance.get(), 4);
        assert_eq!(state.context_history[1].relevance.get(), 9);
    }

    #[test]
    fn yaml_round_trip_is_lossless() {
        let parsed: AgentState = serde_yml::from_str(MASTER_PLAN_YAML).unwrap();
        let reserialized = serde_yml::to_string(&parsed).unwrap();
        let reparsed: AgentState = serde_yml::from_str(&reserialized).unwrap();
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn missing_optional_fields_use_defaults() {
        let yaml = r#"
id: "minimal"
last_gc_timestamp: "2026-05-04T08:00:00Z"
"#;
        let state: AgentState = serde_yml::from_str(yaml).unwrap();
        assert_eq!(state.id, "minimal");
        assert!(state.learned_rules.is_empty());
        assert!(state.active_task.is_none());
        assert!(state.context_history.is_empty());
    }

    #[test]
    fn relevance_zero_round_trips() {
        // The governor drops entries at relevance 0. Make sure the schema
        // can represent and round-trip this sentinel without surprise.
        let entry = ContextEntry {
            summary: "about to be dropped".into(),
            relevance: Relevance::new(0).unwrap(),
        };
        let yaml = serde_yml::to_string(&entry).unwrap();
        let parsed: ContextEntry = serde_yml::from_str(&yaml).unwrap();
        assert_eq!(parsed.relevance.get(), 0);
        assert_eq!(parsed, entry);
    }

    #[test]
    fn empty_artifact_list_round_trips() {
        let task = ActiveTask {
            intent: "test".into(),
            status: TaskStatus::InProgress,
            current_artifacts: vec![],
        };
        let yaml = serde_yml::to_string(&task).unwrap();
        let parsed: ActiveTask = serde_yml::from_str(&yaml).unwrap();
        assert_eq!(parsed, task);
    }

    #[test]
    fn relevance_above_max_fails_to_parse() {
        // Out-of-range values must NOT silently succeed. This test guards
        // the M5 governor, which branches on relevance and would corrupt
        // its decay logic if u8::MAX values slipped through.
        let yaml = "summary: 'too high'\nrelevance: 42\n";
        let result: Result<ContextEntry, _> = serde_yml::from_str(yaml);
        assert!(
            result.is_err(),
            "expected parse failure for relevance=42, got {result:?}"
        );
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("0..=10"),
            "error message should mention the valid range, got: {err_msg}"
        );
    }

    #[test]
    fn invalid_task_status_fails_to_parse() {
        // Free-form status strings are forbidden. Only the four enum
        // variants are valid. This test guards M3, where the consolidation
        // prompt instructs the LLM to use exactly these vocab items.
        let yaml = r#"
intent: "test"
status: "totally_made_up_status"
"#;
        let result: Result<ActiveTask, _> = serde_yml::from_str(yaml);
        assert!(
            result.is_err(),
            "expected parse failure for invalid status, got {result:?}"
        );
    }
}
