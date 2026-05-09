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
use std::fs::OpenOptions;
use std::io::Write;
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

fn debug_log(
    run_id: &str,
    hypothesis_id: &str,
    location: &str,
    message: &str,
    data: serde_json::Value,
) {
    let payload = serde_json::json!({
        "sessionId": "e6c5c4",
        "runId": run_id,
        "hypothesisId": hypothesis_id,
        "location": location,
        "message": message,
        "data": data,
        "timestamp": chrono::Utc::now().timestamp_millis(),
    });
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("/Users/carrickcheah/Project/root_ai/.cursor/debug-e6c5c4.log")
    {
        let _ = writeln!(file, "{payload}");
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
    let run_id = format!("pre-fix-{}", chrono::Utc::now().timestamp_millis());

    for (i, q) in qs.iter().enumerate() {
        let cat = category_name(q.category);
        let gold = match q.answer.as_ref() {
            Some(v) => answer_str(v),
            None => continue, // shouldn't hit (cat 5 filtered) but be safe
        };

        // PRISM 3-agent retrieval (Analyzer → Selector → Adder, 3 iter):
        // [Analyzer] decompose into 3 sub-goals.
        // [Recall] retrieve per sub-goal + original.
        // [Selector] LLM picks the most relevant top-20 from merged pool.
        // [Adder] LLM identifies missing evidence, generates 1 follow-up
        //         retrieval; merge again, re-Select.
        // Repeat Selector⇄Adder for 2 iterations (Adder N=2 to bound cost).

        // ---- Analyzer ----
        let analyzer_prompt = format!(
            "Decompose this question into 3 sub-goals. Each sub-goal is a SHORT search-style sub-query targeting one aspect (entity, time, action, location). Output ONLY a JSON array of 3 strings.\n\nQuestion: {}",
            q.question
        );
        let sub_goals: Vec<String> = match chat
            .complete(CompletionRequest {
                model: deployment.clone(),
                system: Some(
                    "You are the Analyzer. Decompose multi-hop questions. Output ONLY a JSON array of strings.".into(),
                ),
                messages: vec![Message { role: Role::User, content: analyzer_prompt }],
                max_tokens: 1024,
            })
            .await
        {
            Ok(resp) => {
                let text = resp.text.trim();
                let s = text.find('[').unwrap_or(0);
                let e = text.rfind(']').map(|i| i + 1).unwrap_or(text.len());
                serde_json::from_str::<Vec<String>>(&text[s..e]).ok().filter(|v| !v.is_empty()).unwrap_or_default()
            }
            Err(_) => Vec::new(),
        };

        // ---- Initial multi-query retrieval ----
        let mut pool: Vec<Memory> = Vec::new();
        let mut pool_ids: std::collections::HashSet<uuid::Uuid> = std::collections::HashSet::new();
        let queries: Vec<&str> = std::iter::once(q.question.as_str())
            .chain(sub_goals.iter().map(|s| s.as_str()))
            .collect();
        for sub in &queries {
            if let Ok(mems) = recall(
                &storage,
                &embedder,
                &chat,
                &deployment,
                &scope,
                sub,
                &retrieve_cfg,
            )
            .await
            {
                for m in mems {
                    if pool_ids.insert(m.id) {
                        pool.push(m);
                    }
                }
            }
        }

        // ---- Selector⇄Adder loop (2 iterations) ----
        for _iter in 0..2 {
            // [Selector] pick most relevant top-20 from current pool
            if pool.len() > 20 {
                let numbered = pool
                    .iter()
                    .enumerate()
                    .map(|(idx, m)| format!("[{idx}] {}", m.content))
                    .collect::<Vec<_>>()
                    .join("\n");
                let sel_prompt = format!(
                    "Question: {}\n\nCandidates:\n{}\n\nReturn the indices of the 20 MOST RELEVANT candidates, ranked best first. Output ONLY a comma-separated list of integer indices.",
                    q.question, numbered
                );
                if let Ok(resp) = chat.complete(CompletionRequest {
                    model: deployment.clone(),
                    system: Some("You are the Selector. Filter for precision. Output ONLY comma-separated integer indices.".into()),
                    messages: vec![Message { role: Role::User, content: sel_prompt }],
                    max_tokens: 1024,
                }).await {
                    let raw = resp.text.trim();
                    let mut keep: Vec<Memory> = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    for tok in raw.split(',') {
                        if let Ok(idx) = tok.trim().parse::<usize>()
                            && idx < pool.len() && seen.insert(idx) {
                            keep.push(pool[idx].clone());
                            if keep.len() >= 20 { break; }
                        }
                    }
                    if !keep.is_empty() { pool = keep; }
                }
            }

            // [Adder] identify gap, generate 1 follow-up sub-query
            let context_summary = pool
                .iter()
                .take(20)
                .map(|m| m.content.chars().take(150).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            let adder_prompt = format!(
                "Question: {}\n\nEvidence so far:\n{}\n\nIs there a SPECIFIC missing piece of information needed to answer? If yes, output ONE short search query to find it. If no, output exactly: NONE",
                q.question, context_summary
            );
            if let Ok(resp) = chat
                .complete(CompletionRequest {
                    model: deployment.clone(),
                    system: Some(
                        "You are the Adder. Identify gaps. Output ONE short query, or NONE.".into(),
                    ),
                    messages: vec![Message {
                        role: Role::User,
                        content: adder_prompt,
                    }],
                    max_tokens: 256,
                })
                .await
            {
                let new_q = resp
                    .text
                    .trim()
                    .trim_matches(|c: char| c == '"' || c == '\'' || c == '.')
                    .to_string();
                if !new_q.is_empty() && new_q.to_uppercase() != "NONE" && new_q.len() < 200 {
                    if let Ok(mems) = recall(
                        &storage,
                        &embedder,
                        &chat,
                        &deployment,
                        &scope,
                        &new_q,
                        &retrieve_cfg,
                    )
                    .await
                    {
                        for m in mems {
                            if pool_ids.insert(m.id) {
                                pool.push(m);
                            }
                        }
                    }
                } else {
                    break; // Adder says NONE - converged
                }
            }
        }

        let mut memories: Vec<Memory> = pool;
        memories.truncate(TOP_K);
        // #region agent log
        debug_log(
            &run_id,
            "H1",
            "examples/locomo_conv1.rs:recall_result",
            "Recall output shape for this question",
            serde_json::json!({
                "questionIndex": i + 1,
                "category": cat,
                "question": q.question,
                "retrievedCount": memories.len(),
                "topMemorySnippets": memories.iter().take(5).map(|m| m.content.chars().take(120).collect::<String>()).collect::<Vec<_>>(),
                "topHasSessionDate": memories.iter().take(5).map(|m| m.session_date.map(|d| d.to_rfc3339())).collect::<Vec<_>>(),
            }),
        );
        // #endregion
        let mem_block: String = if memories.is_empty() {
            "(no memories retrieved)".to_string()
        } else {
            memories
                .iter()
                .map(|m| {
                    let date_prefix = m
                        .session_date
                        .map(|d| format!("[session_date:{}] ", d.format("%Y-%m-%d")))
                        .unwrap_or_default();
                    format!("- {}{}", date_prefix, m.content)
                })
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

Work through Steps 1-8, then give your final answer after "ANSWER:". The answer must contain the verbatim span from your <evidence> block."#,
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
        // #region agent log
        debug_log(
            &run_id,
            "H3",
            "examples/locomo_conv1.rs:answer_generated",
            "Answer produced for question",
            serde_json::json!({
                "questionIndex": i + 1,
                "category": cat,
                "question": q.question,
                "answer": answer,
                "gold": gold,
            }),
        );
        // #endregion

        // Judge — STRICT mode (user request 2026-05-09). Removes the
        // lenient PARTIAL CREDIT / DATE TOLERANCE / SEMANTIC OVERLAP /
        // SAME REFERENT rules that produced false-positives like
        // marking "around January" RIGHT against gold "February" or
        // "February 8, 2023" RIGHT against gold "a few years ago".
        // When in doubt, mark WRONG.
        let judge_user = format!(
            "Label the generated answer as CORRECT or WRONG.\n\n## STRICT mode\n\n\
             Mark CORRECT only when the generated answer carries the SAME factual content as the gold answer. Word order and minor formatting (\"May 10, 2023\" = \"10 May, 2023\") do not matter; the FACTS must match.\n\n\
             ## Mark WRONG when ANY of these apply\n\n\
             1. **DATE MISMATCH**: For temporal questions, the generated answer's date does not align with the gold's date.\n\
                - WRONG: gold \"February, 2023\"        gen \"around January, 2023\"\n\
                - WRONG: gold \"A few years ago\"       gen \"February 8, 2023\"\n\
                - WRONG: gold \"19 January, 2023\"      gen \"January 2023\"  (gold has a specific day; generated dropped it)\n\
                - CORRECT: gold \"19 January, 2023\"    gen \"January 19, 2023\"  (same date, different word order)\n\
                - CORRECT: gold \"January, 2023\"       gen \"January 19, 2023\"  (specific is consistent with month-only gold)\n\n\
             2. **WRONG ENTITY**: The generated answer names a different person, place, or thing than the gold.\n\n\
             3. **VAGUE PROSE INSTEAD OF FACT**: For a factual question, the generated answer abstracts to a category or feeling rather than naming the specific fact in the gold (e.g. gold \"They lost their jobs and started businesses\" vs gen \"They share dreams\" — WRONG).\n\n\
             4. **MISSING KEY FACT**: Gold lists a specific item that the generated answer does NOT contain.\n\n\
             5. **DIFFERENT WORD WITH DIFFERENT MEANING**: Synonyms with similar valence may be acceptable, but if the gold uses a SPECIFIC word and the generated answer uses an unrelated word, mark WRONG (e.g. gold \"magical\" vs gen \"freedom\" — WRONG).\n\n\
             ## When in doubt, mark WRONG.\n\n\
             ## Question\n\
             Question: {}\n\
             Gold answer: {gold}\n\
             Generated answer: {answer}\n\n\
             Return JSON with \"reasoning\" (one sentence explaining the decision) and \"label\" (CORRECT or WRONG). Do NOT include both labels.",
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
        // #region agent log
        debug_log(
            &run_id,
            "H4",
            "examples/locomo_conv1.rs:judge_verdict",
            "Judge output and parsed verdict",
            serde_json::json!({
                "questionIndex": i + 1,
                "category": cat,
                "question": q.question,
                "judgeRaw": verdict_raw,
                "judgeLabelUpper": label_upper,
                "correct": correct,
            }),
        );
        // #endregion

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
