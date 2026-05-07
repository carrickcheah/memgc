//! LoCoMo conv 1 retrieval + answer test in pure Rust.
//!
//! Opens the SQLite DB the Python bench already ingested into
//! (`.memgc-bench-dbs/locomo_1_a3b3f03b.db`), runs the 81 conv-1
//! questions through `memgc::retrieve()` + an Azure GPT-5.5 answerer
//! and judge, and prints one streaming line per question plus a final
//! score table. Bypasses the Python harness entirely.
//!
//! ## Usage
//!
//! ```bash
//! cd rust-now
//! set -a && source .env && set +a
//! cargo run --release --example locomo_conv1 2>&1 | tee /tmp/locomo-rust-conv1.log
//! ```
//!
//! Watch live from another shell:
//!
//! ```bash
//! tail -f /tmp/locomo-rust-conv1.log
//! ```
//!
//! Required env vars: `AZURE_OPENAI_API_KEY`, `AZURE_OPENAI_BASE_URL`,
//! `AZURE_OPENAI_API_VERSION`, `AZURE_OPENAI_DEPLOYMENT`.

use memgc::llm::{
    AzureOpenAIClient, AzureOpenAIEmbedder, CompletionRequest, LlmClient, Message, Role,
};
use memgc::memory::Memory;
use memgc::retrieve::{RetrieveConfig, recall};
use memgc::storage::SqliteStorage;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::time::Instant;

// memgc now has a single public retrieval entry point: `recall`.
// Multi-query hybrid (BM25 + vector cosine + LLM query expansion)
// fused via N-list RRF.

// Defaults to the Rust-side ingest (locomo_ingest example); override with
// MEMGC_DB_URL / MEMGC_SCOPE env vars to point at a Python-bench DB.
const DEFAULT_DB_URL: &str = "sqlite:///Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/.memgc-bench-dbs/locomo_1_rust_v1.db";
const DEFAULT_SCOPE: &str = "locomo_1_rust_v1";
const DATASET: &str =
    "/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/datasets/locomo/locomo10.json";
const TOP_K: usize = 50;
const CONV_INDEX: usize = 1;

#[derive(Deserialize)]
struct Conv {
    qa: Vec<Qa>,
    #[serde(default)]
    conversation: serde_json::Map<String, serde_json::Value>,
}

/// Find the latest `session_N_date_time` value in the conversation map
/// (sorted numerically by N). Returned as the human string the dataset
/// uses, e.g. "6:46 pm on 23 July, 2023". Falls back to a 2023 stub
/// when nothing matches.
fn latest_session_date(conv: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut sessions: Vec<(u32, &str)> = conv
        .iter()
        .filter_map(|(k, v)| {
            let n_str = k.strip_prefix("session_")?.strip_suffix("_date_time")?;
            let n: u32 = n_str.parse().ok()?;
            Some((n, v.as_str()?))
        })
        .collect();
    sessions.sort_by_key(|(n, _)| *n);
    sessions
        .last()
        .map(|(_, s)| (*s).to_string())
        .unwrap_or_else(|| "2023".to_string())
}

#[derive(Deserialize)]
struct Qa {
    question: String,
    #[serde(default)]
    answer: Option<serde_json::Value>,
    category: i64,
}

fn category_name(c: i64) -> &'static str {
    match c {
        1 => "multi-hop",
        2 => "temporal",
        3 => "open-domain",
        4 => "single-hop",
        5 => "adversarial",
        _ => "unknown",
    }
}

fn answer_str(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    // No CLI flags — `recall` is the single retrieval method.
    let api_key = env::var("AZURE_OPENAI_API_KEY")
        .expect("AZURE_OPENAI_API_KEY missing — did you `source rust-now/.env`?");
    let endpoint = env::var("AZURE_OPENAI_BASE_URL")
        .expect("AZURE_OPENAI_BASE_URL missing — did you `source rust-now/.env`?");
    let api_version =
        env::var("AZURE_OPENAI_API_VERSION").unwrap_or_else(|_| "2025-04-01-preview".into());
    let deployment = env::var("AZURE_OPENAI_DEPLOYMENT").unwrap_or_else(|_| "gpt-5.5".into());
    let db_url = env::var("MEMGC_DB_URL").unwrap_or_else(|_| DEFAULT_DB_URL.into());
    let scope = env::var("MEMGC_SCOPE").unwrap_or_else(|_| DEFAULT_SCOPE.into());

    // Embedding config (only used by hybrid + expanded modes)
    let embed_endpoint = env::var("AZURE_EMBEDDING_BASE_URL").unwrap_or_else(|_| endpoint.clone());
    let embed_api_version =
        env::var("AZURE_EMBEDDING_API_VERSION").unwrap_or_else(|_| "2023-05-15".into());
    let embed_deployment = env::var("AZURE_EMBEDDING_DEPLOYMENT")
        .or_else(|_| env::var("OPENAI_EMBEDDING_MODEL"))
        .unwrap_or_else(|_| "text-embedding-3-large".into());
    let embed_dims: usize = env::var("AZURE_EMBEDDING_DIMENSIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3072); // text-embedding-3-large default

    eprintln!("=== LoCoMo conv {CONV_INDEX} — Rust harness (recall) ===");
    eprintln!("DB: {db_url}");
    eprintln!("Scope: {scope}");
    eprintln!("Chat deployment: {deployment}");
    eprintln!("Embed deployment: {embed_deployment} (dims={embed_dims})");
    eprintln!();

    // -------- Load conv 1 questions --------
    let raw = fs::read_to_string(DATASET)?;
    let convs: Vec<Conv> = serde_json::from_str(&raw)?;
    let conv = &convs[CONV_INDEX];
    let qs: Vec<&Qa> = conv
        .qa
        .iter()
        .filter(|q| (1..=4).contains(&q.category))
        .collect();
    let reference_date = latest_session_date(&conv.conversation);
    eprintln!("Questions: {} (categories 1..=4)", qs.len());
    eprintln!("Reference date: {reference_date}");

    // -------- Open storage + chat client (+ embedder if needed) --------
    let storage = SqliteStorage::open(&db_url).await?;
    let chat = AzureOpenAIClient::new(&api_key, &endpoint, &deployment, &api_version);
    let embedder = AzureOpenAIEmbedder::new(
        &api_key,
        &embed_endpoint,
        &embed_deployment,
        &embed_api_version,
        embed_dims,
    );
    // include_profile=false because the profile-splice experiment
    // regressed conv-1 by 1.2 pts (28K-char profile dilutes per-memory
    // temporal signal). Knob kept for future curated-profile attempts.
    let retrieve_cfg = RetrieveConfig {
        limit: TOP_K,
        include_profile: false,
        ..RetrieveConfig::default()
    };

    // -------- Per-question loop --------
    let mut total_correct = 0usize;
    let mut total_seen = 0usize;
    let mut by_cat: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    let start = Instant::now();

    for (i, q) in qs.iter().enumerate() {
        let cat = category_name(q.category);
        let gold = match q.answer.as_ref() {
            Some(v) => answer_str(v),
            None => continue, // shouldn't hit (cat 5 filtered) but be safe
        };

        // Retrieve top-K memories via the single `recall` entry point.
        // Graceful: log + empty Vec on any retrieve error so a single
        // Azure hiccup doesn't kill the run.
        let memories: Vec<Memory> = match recall(
            &storage,
            &embedder,
            &chat,
            &deployment,
            &scope,
            &q.question,
            &retrieve_cfg,
        )
        .await
        {
            Ok(m) => m,
            Err(e) => {
                eprintln!("[recall SKIP {}/{}] {e}", i + 1, qs.len());
                Vec::new()
            }
        };
        let mem_block: String = if memories.is_empty() {
            "(no memories retrieved)".to_string()
        } else {
            memories
                .iter()
                .map(|m| format!("- {}", m.content))
                .collect::<Vec<_>>()
                .join("\n")
        };

        // Answerer — ported from memory-benchmarks/benchmarks/locomo/
        // prompts.py ANSWER_GENERATION_PROMPT. The 7-step rubric
        // (scan-all → entity-verify → combine → select-most-specific →
        // temporal-grounding → inclusion-check → commit-direct) is what
        // moves multi-hop and temporal scores out of the basement.
        // Graceful: if Azure rejects with content_filter or any other
        // LLM error, count as WRONG and continue.
        let ans_user = format!(
            r#"You are answering a question using retrieved memories from past conversations. Follow these reasoning steps IN ORDER.

## Step 1: SCAN ALL MEMORIES
Read EVERY memory below from first to last. For each one that contains information relevant to the question, note it. Do NOT stop after finding the first relevant memory — important details are often scattered across many memories, including ones far down the list. Give equal weight to ALL memories regardless of position.

## Step 2: ENTITY VERIFICATION
Confirm each relevant memory is about the correct person/entity. If the question asks "What does Person A like?" and a memory says "Person B likes X", do NOT use that memory to answer about Person A. In two-person conversations, both speakers' actions are relevant — but always check the attribution is correct.

## Step 3: COMBINE AND CROSS-REFERENCE
- COMBINE facts from multiple memories about the same topic.
- For listing/counting questions, extract EVERY distinct item from ALL memories. Enumerate explicitly before counting.
- DECOMPOSE complex sentences: a single memory may contain multiple distinct facts, each could be the answer.
- Connect related facts across memories (e.g. "nearby lake" + "Lake Tahoe is great for kayaking" → the nearby lake IS Lake Tahoe).

## Step 4: SELECT THE BEST ANSWER
- Do NOT assume the highest-ranked memory is correct. A lower-ranked memory that directly answers the question beats a higher-ranked one only tangentially related.
- ALWAYS choose the MOST SPECIFIC detail (proper name, title, number) over generic descriptions.
- Report what someone actually DID, not what was offered to them. "Has not tried X yet" means X was NOT done.

## Step 5: TEMPORAL GROUNDING
These conversations took place around {reference_date}. All events occurred in 2022-2024.
- Calculate time relative to this date, NOT today.
- Use dates explicitly stated in memory text. Do not invent or estimate dates.
- For "how long" questions, find start and end dates explicitly, then compute.
- TEMPORAL DISAMBIGUATION: when multiple instances of similar events exist, enumerate them with dates before picking. Past tense + "the" → instance closest to (and before) reference date. Future tense → earliest planned date.

## Step 6: INCLUSION CHECK (for lists and counts)
If you found items you're tempted to exclude — STOP. Include them unless you have STRONG evidence they are wrong.

## Step 7: COMMIT AND ANSWER
Give a direct, specific answer. NEVER say "not specified", "not mentioned", "no record" — if ANY memory contains relevant information, give the best answer from available evidence. NEVER invent specific names, titles, places, or dates that don't appear in any memory.

# Memories
{mem_block}

# Question
{question}

Work through Steps 1-7, then give your final answer after "ANSWER:"."#,
            reference_date = reference_date,
            mem_block = mem_block,
            question = q.question,
        );
        let answer = match chat
            .complete(CompletionRequest {
                model: deployment.clone(),
                system: Some(
                    "You answer questions using only the retrieved memories provided. Work through the 7 reasoning steps, then commit to a direct answer after 'ANSWER:'."
                        .into(),
                ),
                messages: vec![Message { role: Role::User, content: ans_user }],
                max_tokens: 4096,
            })
            .await
        {
            Ok(resp) => {
                // Strip the chain-of-thought scaffolding — the judge only
                // wants the final answer, not the 7-step reasoning trace.
                let raw = resp.text.trim();
                match raw.rsplit_once("ANSWER:") {
                    Some((_, after)) => after.trim().to_string(),
                    None => raw.to_string(),
                }
            }
            Err(e) => {
                eprintln!("[answerer SKIP {}/{}] {e}", i + 1, qs.len());
                "(answerer error)".to_string()
            }
        };

        // Judge — ported from memory-benchmarks/benchmarks/locomo/prompts.py.
        // The bench's elaborate judge accepts paraphrases, partial credit,
        // semantic overlap, date tolerance — addresses the strict-match
        // failure mode (49% of our wrongs were format-only mismatches).
        let judge_user = format!(
            "Label the generated answer as CORRECT or WRONG.\n\n## Rules\n\n\
             1. **PARTIAL CREDIT**: If the generated answer includes AT LEAST ONE correct item from the gold answer's list, mark CORRECT. Getting 1 out of 2, 2 out of 4, etc. is always acceptable. Only mark WRONG if NONE of the gold answer items appear.\n\n\
             2. **PARAPHRASES COUNT**: Same concept in different words is CORRECT. \"Chocolate raspberry tart\" = \"chocolate cake with raspberries\". Emotions in the same valence count as paraphrases: \"proud\" = \"fulfilled\" = \"accomplished\". Judge semantic meaning, not exact wording.\n\n\
             3. **EXTRA DETAIL IS FINE**: A longer answer that includes the gold answer's key facts plus additional information is CORRECT. Never penalize for being more detailed or specific.\n\n\
             4. **DATE TOLERANCE**: Dates within 14 days of each other are CORRECT. Different word order is CORRECT (\"May 10, 2023\" = \"10 May, 2023\"). A specific date (e.g., \"May 10, 2023\") that is consistent with a vague reference (e.g., \"May 2023\") is CORRECT. Durations within 50% are CORRECT (e.g., \"5 months\" matches \"six months\").\n\n\
             5. **SEMANTIC OVERLAP**: Judge whether the generated answer addresses the same topic and captures the core idea of the gold. Different wording, phrasing, or level of detail should not result in WRONG if the underlying concept matches.\n\n\
             6. **SAME REFERENT**: If the generated answer mentions the same named entity, character, person, or concept as the gold, mark CORRECT — even with different physical description or extra details.\n\n\
             7. **FOCUS ON KNOWLEDGE, NOT WORDING**: Only mark WRONG when the generated answer demonstrates a genuinely different or incorrect understanding.\n\n\
             ## ONLY mark WRONG if:\n\
             - The generated answer contains ZERO correct items from the gold answer\n\
             - The answer addresses a completely different topic\n\n\
             ## Question\n\
             Question: {}\n\
             Gold answer: {gold}\n\
             Generated answer: {answer}\n\n\
             Return JSON with \"reasoning\" (one sentence) and \"label\" (CORRECT or WRONG). Do NOT include both labels.",
            q.question
        );
        let verdict_raw = match chat
            .complete(CompletionRequest {
                model: deployment.clone(),
                system: Some(
                    "You are evaluating conversational AI memory recall. Return JSON only with the format requested.".into(),
                ),
                messages: vec![Message { role: Role::User, content: judge_user }],
                max_tokens: 1024,
            })
            .await
        {
            Ok(resp) => resp.text.trim().to_string(),
            Err(e) => {
                eprintln!("[judge SKIP {}/{}] {e}", i + 1, qs.len());
                String::new()
            }
        };
        // Parse JSON {"reasoning":"...","label":"CORRECT|WRONG"} — fallback to
        // raw substring scan if the model didn't emit clean JSON.
        let label_upper = match serde_json::from_str::<serde_json::Value>(&verdict_raw) {
            Ok(v) => v
                .get("label")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_uppercase(),
            Err(_) => verdict_raw.to_uppercase(),
        };
        let correct = label_upper.contains("CORRECT") && !label_upper.contains("WRONG");

        if correct {
            total_correct += 1;
        }
        total_seen += 1;
        let entry = by_cat.entry(cat).or_insert((0, 0));
        entry.1 += 1;
        if correct {
            entry.0 += 1;
        }

        let pct = total_correct as f64 / total_seen as f64 * 100.0;
        let v = if correct { "RIGHT" } else { "WRONG" };
        let q_short: String = q.question.chars().take(60).collect();
        let a_short: String = answer.chars().take(50).collect();
        let g_short: String = gold.chars().take(40).collect();
        println!(
            "[{:02}/{}] [{:11}] {} | A: {} | gold: {} | {}  ({}/{} = {:.1}%)",
            i + 1,
            qs.len(),
            cat,
            q_short,
            a_short,
            g_short,
            v,
            total_correct,
            total_seen,
            pct,
        );
    }

    println!();
    println!("=== FINAL ===");
    println!(
        "Overall: {}/{} ({:.1}%)",
        total_correct,
        total_seen,
        total_correct as f64 / total_seen as f64 * 100.0
    );
    for (cat, (cor, tot)) in &by_cat {
        println!(
            "  {:12} {}/{} ({:.1}%)",
            cat,
            cor,
            tot,
            *cor as f64 / *tot as f64 * 100.0
        );
    }
    println!("Elapsed: {:.1}s", start.elapsed().as_secs_f64());

    Ok(())
}
