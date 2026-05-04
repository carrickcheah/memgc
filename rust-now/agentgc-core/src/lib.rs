//! AgentGC core — stateless memory-compression layer for autonomous AI agents.
//!
//! See `PLAN.md` at the repository root for the milestone roadmap and locked
//! architectural decisions.

pub mod consolidate;
pub mod extract;
pub mod llm;
pub mod memory;
pub mod retrieve;
pub mod schema;
pub mod storage;

pub use consolidate::consolidate;
pub use extract::extract;
pub use retrieve::retrieve;
pub use schema::AgentState;
