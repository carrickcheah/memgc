//! AgentGC core — stateless memory-compression layer for autonomous AI agents.
//!
//! See `PLAN.md` at the repository root for the milestone roadmap and locked
//! architectural decisions.

pub mod consolidate;
pub mod llm;
pub mod memory;
pub mod schema;
pub mod storage;

pub use consolidate::consolidate;
pub use schema::AgentState;
