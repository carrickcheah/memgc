//! Populate a SQLite database with realistic test data so a developer
//! booting the UI for the first time has something to look at.
//!
//! ```bash
//! cargo run -p agentgc-ui --example seed_demo_db -- --db /tmp/agentgc-demo.db
//! cargo run -p agentgc-ui -- --storage sqlite:///tmp/agentgc-demo.db
//! ```
//!
//! The seed creates four scopes (`agent:devin`, `agent:cs-bot`,
//! `user:alice`, `user:bob`) with a mix of fresh / aged / archived /
//! lineage-chained rows so every view in the UI exercises real data.

use agentgc_core::memory::{Memory, MemoryStatus};
use agentgc_core::storage::{SqliteStorage, Storage};
use chrono::{Duration, Utc};
use clap::Parser;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(about = "Populate a SQLite DB with demo memories for the UI.")]
struct Cli {
    /// Path to write the SQLite DB. Will be created (or appended to)
    /// at the given location.
    #[arg(long, default_value = "/tmp/agentgc-demo.db")]
    db: PathBuf,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let url = format!("sqlite://{}?mode=rwc", cli.db.display());
    let storage = SqliteStorage::open(&url).await?;

    let now = Utc::now();
    let count = seed(&storage, now).await?;
    println!("Seeded {count} memories into {}", cli.db.display());
    println!("Boot the UI:");
    println!("  cargo run -p agentgc-ui -- --storage {url}");
    Ok(())
}

async fn seed(
    storage: &SqliteStorage,
    now: chrono::DateTime<Utc>,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut count = 0;

    // Scope 1 — autonomous coding agent. A fresh row, an aged row,
    // and a low-importance row that the sweep preview will mark as
    // Collect.
    for (content, age_days, importance, tags) in [
        (
            "User wants to refactor the auth middleware to use JWT instead of sessions.",
            0,
            0.8,
            &["auth", "refactor"][..],
        ),
        (
            "Tests for `payment.process()` use mocked network — flag for integration test rewrite.",
            3,
            0.6,
            &["testing", "payments"][..],
        ),
        (
            "Migration 0042 ran cleanly in staging.",
            45,
            0.1,
            &["migration"][..],
        ),
    ] {
        let mut m = Memory::new("agent:devin", content);
        m.created_at = now - Duration::days(age_days);
        m.last_accessed = if age_days < 7 {
            Some(now - Duration::days(age_days))
        } else {
            None
        };
        m.importance = importance;
        m.tags = tags.iter().map(|s| s.to_string()).collect();
        m.recall_count = if age_days < 7 { 4 } else { 0 };
        storage.save(m).await?;
        count += 1;
    }

    // Scope 2 — customer support bot. One row with a meaningful
    // lineage chain (v1 archived → v2 active) so the lineage timeline
    // has something to render.
    let lineage_id = Uuid::now_v7();

    let mut v1 = Memory::new("agent:cs-bot", "Refund policy: 30 days, full amount.");
    v1.lineage_id = lineage_id;
    v1.version = 1;
    v1.status = MemoryStatus::Archived;
    v1.created_at = now - Duration::days(60);
    v1.tags = vec!["policy".into(), "refunds".into()];
    storage.save(v1).await?;
    count += 1;

    let mut v2 = Memory::new(
        "agent:cs-bot",
        "Refund policy: 60 days, prorated if shipped.",
    );
    v2.lineage_id = lineage_id;
    v2.version = 2;
    v2.created_at = now - Duration::days(2);
    v2.last_accessed = Some(now - Duration::hours(3));
    v2.recall_count = 12;
    v2.importance = 0.9;
    v2.tags = vec!["policy".into(), "refunds".into()];
    storage.save(v2).await?;
    count += 1;

    let mut other = Memory::new(
        "agent:cs-bot",
        "Customer mentioned they prefer email over chat.",
    );
    other.created_at = now - Duration::hours(6);
    other.last_accessed = Some(now - Duration::hours(1));
    other.recall_count = 2;
    other.importance = 0.55;
    other.tags = vec!["preference".into(), "comms".into()];
    storage.save(other).await?;
    count += 1;

    // Scope 3 — alice. Several short rows representing a personal
    // memory store: preferences, schedule, important dates.
    for (content, age_days, importance, tags) in [
        (
            "Alice prefers tea over coffee.",
            1,
            0.4,
            &["preference"][..],
        ),
        ("Alice's birthday is March 12.", 5, 0.7, &["dates"][..]),
        (
            "Alice is allergic to penicillin.",
            10,
            0.95,
            &["medical", "allergy"][..],
        ),
        (
            "Alice mentioned she's planning a trip to Lisbon in October.",
            2,
            0.5,
            &["travel"][..],
        ),
    ] {
        let mut m = Memory::new("user:alice", content);
        m.created_at = now - Duration::days(age_days);
        m.last_accessed = Some(now - Duration::days(age_days / 2));
        m.importance = importance;
        m.tags = tags.iter().map(|s| s.to_string()).collect();
        m.recall_count = (age_days / 3) as u32;
        storage.save(m).await?;
        count += 1;
    }

    // Scope 4 — bob. One TTL'd row that the sweep preview will mark
    // as Expire.
    let mut ephemeral = Memory::new("user:bob", "One-time login code: 472913");
    ephemeral.created_at = now - Duration::hours(1);
    ephemeral.ttl_seconds = Some(60); // expired
    ephemeral.importance = 0.3;
    ephemeral.tags = vec!["ephemeral".into(), "auth".into()];
    storage.save(ephemeral).await?;
    count += 1;

    let mut bob_persistent = Memory::new("user:bob", "Bob's home airport is SFO.");
    bob_persistent.created_at = now - Duration::days(20);
    bob_persistent.last_accessed = Some(now - Duration::days(2));
    bob_persistent.importance = 0.6;
    bob_persistent.tags = vec!["travel".into()];
    bob_persistent.recall_count = 5;
    storage.save(bob_persistent).await?;
    count += 1;

    Ok(count)
}
