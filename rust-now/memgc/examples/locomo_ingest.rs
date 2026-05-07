//! Pure-Rust LoCoMo ingest for conv 1.
//!
//! Loads `datasets/locomo/locomo10.json`, parses each session's date
//! and messages, and calls `extract_with_session_date(scope, "{Speaker}:
//! {text}", session_at)` for every chunk. Writes into a fresh SQLite DB
//! that `locomo_conv1.rs` can then query. Replaces the Python bench's
//! ingest path for testing memgc end-to-end in Rust.
//!
//! ## Usage
//!
//! ```bash
//! cd rust-now
//! set -a && source .env && set +a
//! cargo run --release --example locomo_ingest 2>&1 | tee /tmp/locomo-rust-ingest.log
//! ```
//!
//! On completion, run the question phase:
//!
//! ```bash
//! cargo run --release --example locomo_conv1 -- --mode plain
//! ```

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use memgc::extract::extract_with_session_date;
use memgc::llm::{AzureOpenAIClient, AzureOpenAIEmbedder, Embedder};
use memgc::memory::Memory;
use memgc::storage::{SqliteStorage, Storage};
use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::fs;
use std::time::Instant;

const DB_PATH: &str = "/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.memgc-bench-dbs/locomo_1_rust_v1.db";
const SCOPE: &str = "locomo_1_rust_v1";
const DATASET: &str =
    "/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/datasets/locomo/locomo10.json";
const CONV_INDEX: usize = 1;

#[derive(Deserialize)]
struct Entry {
    conversation: HashMap<String, serde_json::Value>,
}

#[derive(Deserialize, Debug)]
struct Message {
    speaker: String,
    #[serde(default)]
    dia_id: String,
    #[serde(default)]
    text: String,
}

/// Parse formats like "4:04 pm on 20 January, 2023".
fn parse_session_date(s: &str) -> Option<DateTime<Utc>> {
    // Split into "TIME on DATE"
    let (time_part, date_part) = s.split_once(" on ")?;
    let time_part = time_part.trim();
    let date_part = date_part.trim();

    // Parse time: e.g. "4:04 pm" / "11:30 am"
    let t = NaiveTime::parse_from_str(time_part, "%-I:%M %P")
        .or_else(|_| NaiveTime::parse_from_str(time_part, "%I:%M %P"))
        .ok()?;

    // Parse date: e.g. "20 January, 2023"
    let cleaned = date_part.replace(',', "");
    let d = NaiveDate::parse_from_str(&cleaned, "%-d %B %Y")
        .or_else(|_| NaiveDate::parse_from_str(&cleaned, "%d %B %Y"))
        .ok()?;

    Utc.from_local_datetime(&NaiveDateTime::new(d, t)).single()
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let api_key = env::var("AZURE_OPENAI_API_KEY")
        .expect("AZURE_OPENAI_API_KEY missing — `source rust-now/.env`?");
    let endpoint = env::var("AZURE_OPENAI_BASE_URL")
        .expect("AZURE_OPENAI_BASE_URL missing — `source rust-now/.env`?");
    let api_version =
        env::var("AZURE_OPENAI_API_VERSION").unwrap_or_else(|_| "2025-04-01-preview".into());
    let deployment = env::var("AZURE_OPENAI_DEPLOYMENT").unwrap_or_else(|_| "gpt-5.5".into());

    let embed_endpoint = env::var("AZURE_EMBEDDING_BASE_URL").unwrap_or_else(|_| endpoint.clone());
    let embed_api_version =
        env::var("AZURE_EMBEDDING_API_VERSION").unwrap_or_else(|_| "2023-05-15".into());
    let embed_deployment = env::var("AZURE_EMBEDDING_DEPLOYMENT")
        .or_else(|_| env::var("OPENAI_EMBEDDING_MODEL"))
        .unwrap_or_else(|_| "text-embedding-3-large".into());
    let embed_dims: usize = env::var("AZURE_EMBEDDING_DIMENSIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3072);

    eprintln!("=== LoCoMo conv {CONV_INDEX} — Rust ingest ===");
    eprintln!("DB: sqlite://{DB_PATH}");
    eprintln!("Scope: {SCOPE}");
    eprintln!("Chat deployment: {deployment}");
    eprintln!("Embed deployment: {embed_deployment} (dims={embed_dims})");
    eprintln!();

    // -------- Load conv 1 --------
    let raw = fs::read_to_string(DATASET)?;
    let entries: Vec<Entry> = serde_json::from_str(&raw)?;
    let conv = &entries[CONV_INDEX].conversation;

    // Collect (session_index, session_at, Vec<Message>) tuples in order.
    let mut sessions: Vec<(u32, DateTime<Utc>, Vec<Message>)> = Vec::new();
    let mut idx = 1u32;
    loop {
        let key = format!("session_{idx}");
        let date_key = format!("session_{idx}_date_time");
        match (conv.get(&key), conv.get(&date_key)) {
            (Some(msgs_v), Some(date_v)) => {
                let date_str = date_v.as_str().unwrap_or("");
                let session_at = parse_session_date(date_str)
                    .unwrap_or_else(|| panic!("could not parse session date: {date_str:?}"));
                let msgs: Vec<Message> = serde_json::from_value(msgs_v.clone())?;
                sessions.push((idx, session_at, msgs));
                idx += 1;
            }
            _ => break,
        }
    }
    let total_msgs: usize = sessions.iter().map(|(_, _, m)| m.len()).sum();
    eprintln!(
        "Sessions: {} | total messages: {total_msgs}",
        sessions.len()
    );

    // -------- Open storage + LLM --------
    let url = format!("sqlite://{DB_PATH}?mode=rwc");
    let storage = SqliteStorage::open(&url).await?;
    let llm = AzureOpenAIClient::new(&api_key, &endpoint, &deployment, &api_version);
    let embedder = AzureOpenAIEmbedder::new(
        &api_key,
        &embed_endpoint,
        &embed_deployment,
        &embed_api_version,
        embed_dims,
    );

    // -------- Ingest loop --------
    let mut saved = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut total_seen = 0usize;
    let start = Instant::now();

    for (session_idx, session_at, msgs) in &sessions {
        eprintln!(
            "-- Session {session_idx} ({}) — {} msgs",
            session_at.format("%Y-%m-%d %H:%M"),
            msgs.len()
        );
        for msg in msgs {
            total_seen += 1;
            // Format: "{Speaker}: {text}" — same envelope the Python
            // bench used so the extracted facts stay speaker-anchored.
            let payload = format!("{}: {}", msg.speaker, msg.text);

            // Step 1: extract a fact, retrying transient LLM errors. Each
            // attempt waits 2 * attempt seconds before the next try.
            let mut mem_opt: Option<Memory> = None;
            for attempt in 1..=4 {
                match extract_with_session_date(
                    &storage,
                    &llm,
                    &deployment,
                    SCOPE,
                    &payload,
                    Some(*session_at),
                )
                .await
                {
                    Ok(Some(mem)) => {
                        mem_opt = Some(mem);
                        break;
                    }
                    Ok(None) => {
                        // No-skip fallback: save the raw "Speaker: text".
                        skipped += 1;
                        mem_opt = Some(
                            Memory::new(SCOPE.to_string(), payload.clone())
                                .with_session_date(*session_at),
                        );
                        break;
                    }
                    Err(e) => {
                        if attempt == 4 {
                            failed += 1;
                            eprintln!(
                                "  [FAIL {}/{}] {} after 4 attempts — {e}",
                                total_seen, total_msgs, msg.dia_id
                            );
                        } else {
                            eprintln!(
                                "  [retry {}/4 {}/{}] {} — {e}",
                                attempt, total_seen, total_msgs, msg.dia_id
                            );
                            tokio::time::sleep(std::time::Duration::from_secs(2 * attempt as u64))
                                .await;
                        }
                    }
                }
            }

            // Step 2: embed + UPSERT, retrying transient embed errors too.
            if let Some(mem) = mem_opt.as_mut() {
                for attempt in 1..=4 {
                    match embedder.embed(vec![mem.content.clone()]).await {
                        Ok(mut vecs) if !vecs.is_empty() => {
                            mem.embedding = Some(vecs.remove(0));
                            break;
                        }
                        Ok(_) => break,
                        Err(e) => {
                            if attempt == 4 {
                                eprintln!(
                                    "  [embed FAIL {}/{}] {} after 4 attempts — {e}",
                                    total_seen, total_msgs, msg.dia_id
                                );
                            } else {
                                tokio::time::sleep(std::time::Duration::from_secs(
                                    2 * attempt as u64,
                                ))
                                .await;
                            }
                        }
                    }
                }
                storage.save(mem.clone()).await?;
                saved += 1;
            }

            if total_seen % 10 == 0 || total_seen == total_msgs {
                let elapsed = start.elapsed().as_secs_f64();
                let rate = total_seen as f64 / elapsed;
                let eta = (total_msgs - total_seen) as f64 / rate.max(0.001);
                eprintln!(
                    "  progress {}/{}  saved={} skipped={} failed={}  elapsed={:.0}s  eta={:.0}s",
                    total_seen, total_msgs, saved, skipped, failed, elapsed, eta,
                );
            }
        }
    }

    println!();
    println!("=== INGEST DONE ===");
    println!("Total messages: {total_msgs}");
    println!("Saved (new memory): {saved}");
    println!("Skipped (no fact): {skipped}");
    println!("Failed: {failed}");
    println!("Elapsed: {:.1}s", start.elapsed().as_secs_f64());
    println!();
    println!("Next step:");
    println!(
        "  cargo run --release --example locomo_conv1 -- --mode plain   # then --mode hybrid / expanded"
    );
    println!(
        "  (note: locomo_conv1 currently points at scope locomo_1_a3b3f03b — update SCOPE/DB_URL constants to {:?} / {:?})",
        SCOPE, DB_PATH,
    );

    Ok(())
}
