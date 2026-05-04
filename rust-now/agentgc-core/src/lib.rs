//! AgentGC core — stateless memory-compression layer for autonomous AI agents.
//!
//! See `PLAN.md` at the repository root for the milestone roadmap and locked
//! architectural decisions.

pub mod agent;
pub mod consolidate;
pub mod extract;
pub mod llm;
pub mod memory;
pub mod retrieve;
pub mod schema;
pub mod storage;

// Top-level re-exports — the recommended public API for AgentGC users.
// The `AgentGC` handle is the entry point for almost all callers; the
// free functions below are kept for fine-grained / advanced use.
pub use agent::AgentGC;
pub use consolidate::consolidate;
pub use extract::extract;
pub use retrieve::retrieve;
pub use schema::AgentState;
