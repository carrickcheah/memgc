//! AgentGC core — stateless memory-compression layer for autonomous AI agents.
//!
//! See `PLAN.md` at the repository root for the milestone roadmap and locked
//! architectural decisions.

pub mod agent;
pub mod consolidate;
pub mod extract;
pub mod governor;
pub mod llm;
pub mod memory;
pub mod retrieve;
pub mod schema;
pub mod storage;
pub mod tokenize;

// Top-level re-exports — the recommended public API for AgentGC users.
// The `AgentGC` handle is the entry point for almost all callers; the
// free functions below are kept for fine-grained / advanced use.
pub use agent::{AgentError, AgentGC, AuditEntry};
pub use consolidate::consolidate;
pub use extract::{extract, extract_multi, extract_window, extract_with_session_date};
pub use governor::{Decision, Governor, GovernorConfig, GovernorError};
pub use llm::{EmbedError, Embedder};
pub use memory::{Memory, MemoryStatus, ScoreBreakdown, TagFrequency};
pub use retrieve::{RetrieveConfig, retrieve, retrieve_hybrid, retrieve_hybrid_expanded};
pub use schema::AgentState;
pub use storage::{DrySweepRow, SweepAction, SweepConfig, SweepStats};
pub use tokenize::count_tokens;
