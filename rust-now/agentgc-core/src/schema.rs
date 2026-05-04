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
    pub status: String,

    #[serde(default)]
    pub current_artifacts: Vec<Artifact>,
}

/// A single artifact the agent has produced or is iterating on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub file: String,
    pub description: String,
}

/// A compressed past observation, with a relevance score that decays over time.
///
/// The governor drops entries when `relevance` reaches 0 — that's the
/// sentinel value, not just a "low" value. Tests guarantee `relevance: 0`
/// round-trips losslessly so the GC pass can rely on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextEntry {
    pub summary: String,
    pub relevance: u8,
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
        let state: AgentState = serde_yml::from_str(MASTER_PLAN_YAML).expect("parse");

        assert_eq!(state.id, "main-loop-01");
        assert_eq!(state.learned_rules.len(), 2);
        assert!(state.learned_rules[0].contains("photorealistic"));

        let task = state.active_task.as_ref().expect("active_task present");
        assert_eq!(task.status, "awaiting_user_input");
        assert_eq!(task.current_artifacts.len(), 1);
        assert_eq!(task.current_artifacts[0].file, "1777754529951-38aabe31.png");

        assert_eq!(state.context_history.len(), 2);
        assert_eq!(state.context_history[0].relevance, 4);
        assert_eq!(state.context_history[1].relevance, 9);
    }

    #[test]
    fn yaml_round_trip_is_lossless() {
        let parsed: AgentState = serde_yml::from_str(MASTER_PLAN_YAML).expect("parse 1");
        let reserialized = serde_yml::to_string(&parsed).expect("serialize");
        let reparsed: AgentState = serde_yml::from_str(&reserialized).expect("parse 2");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn missing_optional_fields_use_defaults() {
        let yaml = r#"
id: "minimal"
last_gc_timestamp: "2026-05-04T08:00:00Z"
"#;
        let state: AgentState = serde_yml::from_str(yaml).expect("parse");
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
            relevance: 0,
        };
        let yaml = serde_yml::to_string(&entry).expect("serialize");
        let parsed: ContextEntry = serde_yml::from_str(&yaml).expect("parse");
        assert_eq!(parsed.relevance, 0);
        assert_eq!(parsed, entry);
    }

    #[test]
    fn empty_artifact_list_round_trips() {
        let task = ActiveTask {
            intent: "test".into(),
            status: "pending".into(),
            current_artifacts: vec![],
        };
        let yaml = serde_yml::to_string(&task).expect("serialize");
        let parsed: ActiveTask = serde_yml::from_str(&yaml).expect("parse");
        assert_eq!(parsed, task);
    }
}
