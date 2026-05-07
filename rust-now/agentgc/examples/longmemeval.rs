//! LongMemEval retrieval-recall harness.
//!
//! Mirrors mempalace's `longmemeval_bench.py` evaluation contract:
//! load the LongMemEval-S cleaned dataset, ingest each question's
//! haystack sessions into AgentGC, retrieve top-K against the question,
//! and score recall@K + NDCG@K against the labelled `answer_session_ids`.
//!
//! ## Why this matters
//!
//! Every system in `docs/validation/competitor-comparison.md` ships a
//! published number on this benchmark. AgentGC didn't, until now.
//! M8b's hybrid recall (vector + BM25 + spread-attenuated entity boost)
//! is the implementation under test; LongMemEval R@5 is the headline
//! number we publish.
//!
//! ## BENCHMARK INTEGRITY
//!
//! Per the M8b-M9-LongMemEval-LocalUI plan: the dev 50 questions in
//! `lme_split_50_450.json` are for tuning (`--subset dev`); the
//! held-out 450 are for the **single** locked-config run
//! (`--subset held-out`). Touching the held-out set during tuning
//! contaminates the publishable score; this harness does not enforce
//! that — the discipline is on the operator. See `LME-C` in the plan.
//!
//! ## Usage
//!
//! ```bash
//! # Tune on dev 50 (LME-B)
//! cargo run --release --example longmemeval -- \
//!     --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
//!     --subset dev
//!
//! # Single held-out 450 run with locked config (LME-C)
//! cargo run --release --example longmemeval -- \
//!     --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
//!     --subset held-out
//!
//! # Smoke run on first N questions, no embedder (lexical-only)
//! cargo run --release --example longmemeval -- \
//!     --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
//!     --limit 5 --lexical-only
//! ```
//!
//! Embedder is the Azure-OpenAI client by default; required env vars:
//! `AZURE_EMBEDDING_API_KEY`, `AZURE_EMBEDDING_ENDPOINT`,
//! `AZURE_EMBEDDING_DEPLOYMENT`, `AZURE_EMBEDDING_API_VERSION`. Pass
//! `--lexical-only` to skip the embedder entirely (search_by_text +
//! BM25 only — the LME-A scaffold path).

use agentgc::llm::{AzureOpenAIEmbedder, Embedder, MockEmbedder};
use agentgc::memory::Memory;
use agentgc::retrieve::{RetrieveConfig, retrieve_hybrid};
use agentgc::storage::{InMemoryStorage, Storage};
use agentgc::tokenize::truncate_to_token_budget;
use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

/// One LongMemEval question + its haystack of sessions. `serde` ignores
/// fields we don't use (e.g. `question_date`, `answer`, `answer_evidence`).
#[derive(Deserialize)]
struct Entry {
    question_id: String,
    question_type: String,
    question: String,
    haystack_sessions: Vec<Vec<Turn>>,
    haystack_session_ids: Vec<String>,
    answer_session_ids: Vec<String>,
}

#[derive(Deserialize)]
struct Turn {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct Split {
    dev: Vec<String>,
    held_out: Vec<String>,
}

/// Per-K aggregate counts. `recall@K = sum / total`.
#[derive(Default, Clone)]
struct MetricBucket {
    recall_any: f64,
    recall_all: f64,
    ndcg: f64,
    n: usize,
}

impl MetricBucket {
    fn add(&mut self, recall_any: f64, recall_all: f64, ndcg: f64) {
        self.recall_any += recall_any;
        self.recall_all += recall_all;
        self.ndcg += ndcg;
        self.n += 1;
    }
    fn mean_recall_any(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.recall_any / self.n as f64
        }
    }
    fn mean_ndcg(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.ndcg / self.n as f64
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse(env::args().skip(1).collect())?;

    eprintln!(
        "LongMemEval harness — data={} subset={:?} limit={} lexical_only={}",
        cli.data.display(),
        cli.subset,
        cli.limit.map_or("all".into(), |n| n.to_string()),
        cli.lexical_only,
    );

    // -----------------------------------------------------------------
    // Load split + data
    // -----------------------------------------------------------------
    let split: Split = serde_json::from_str(&fs::read_to_string(&cli.split)?)?;
    let subset_ids: std::collections::HashSet<String> = match cli.subset {
        SubsetChoice::Dev => split.dev.iter().cloned().collect(),
        SubsetChoice::HeldOut => split.held_out.iter().cloned().collect(),
        SubsetChoice::All => split
            .dev
            .iter()
            .chain(split.held_out.iter())
            .cloned()
            .collect(),
    };
    eprintln!(
        "  Loaded split: {} question_ids in subset",
        subset_ids.len()
    );

    eprintln!(
        "  Reading data file ({:?})...",
        cli.data.metadata().map(|m| m.len()).ok()
    );
    let raw = fs::read_to_string(&cli.data)?;
    let mut entries: Vec<Entry> = serde_json::from_str(&raw)?;
    entries.retain(|e| subset_ids.contains(&e.question_id));
    if let Some(n) = cli.limit {
        entries.truncate(n);
    }
    eprintln!("  Filtered to {} questions", entries.len());

    // -----------------------------------------------------------------
    // Build embedder
    // -----------------------------------------------------------------
    let embedder: LocalEmbedder = if cli.lexical_only {
        // Mock returns a zero-vector queue. InMemoryStorage's vector
        // search rejects zero-norm queries, so retrieve_hybrid falls
        // back to BM25-only. This is the LME-A scaffold path — proves
        // the harness compiles and runs end-to-end without a real
        // embedder; not a publishable hybrid score.
        let dim = 8;
        // Pre-populate with enough zero vectors to cover every
        // expected `embed()` call across all questions (one batch per
        // question for the corpus + one query embed per question, but
        // the corpus path skips the embedder when --lexical-only).
        // Conservative cap: 2 vectors per question.
        let total = entries.len().saturating_mul(2).max(1);
        LocalEmbedder::Mock(MockEmbedder::new(vec![vec![0.0_f32; dim]; total], dim))
    } else {
        LocalEmbedder::Azure(azure_embedder_from_env()?)
    };

    let mut cfg = RetrieveConfig::default();
    if let Some(k) = cli.rrf_k {
        cfg.rrf_k = k;
    }
    if let Some(r) = cli.rrf_weight {
        cfg.rrf_weight = r;
    }
    if let Some(c) = cli.cosine_weight {
        cfg.cosine_weight = c;
    }
    if let Some(c) = cli.candidate_multiplier {
        cfg.candidate_multiplier = c;
    }
    eprintln!(
        "  RetrieveConfig: rrf_k={:.1} rrf_weight={:.2} cosine_weight={:.2} candidate_multiplier={}",
        cfg.rrf_k, cfg.rrf_weight, cfg.cosine_weight, cfg.candidate_multiplier
    );

    let ks: Vec<usize> = vec![1, 3, 5, 10, 30, 50];
    let max_k = *ks.iter().max().unwrap();

    // -----------------------------------------------------------------
    // Per-question loop
    // -----------------------------------------------------------------
    let mut overall: HashMap<usize, MetricBucket> =
        ks.iter().map(|k| (*k, MetricBucket::default())).collect();
    let mut per_type: HashMap<String, HashMap<usize, MetricBucket>> = HashMap::new();
    let start = Instant::now();

    for (i, entry) in entries.iter().enumerate() {
        // Build per-question session corpus. One Memory per session,
        // content = concatenation of user turns (matches mempalace's
        // session-granularity baseline).
        let storage = InMemoryStorage::new();
        let scope = entry.question_id.clone();

        let mut session_docs: Vec<(String, String)> = Vec::new();
        for (turns, sid) in entry
            .haystack_sessions
            .iter()
            .zip(entry.haystack_session_ids.iter())
        {
            let user_text: String = turns
                .iter()
                .filter(|t| t.role == "user")
                .map(|t| t.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if user_text.trim().is_empty() {
                continue;
            }
            session_docs.push((sid.clone(), user_text));
        }

        if session_docs.is_empty() {
            continue;
        }

        // Embed the corpus in chunks of `EMBED_BATCH` to respect the
        // AzureOpenAIEmbedder's 16-input batch cap (we hit it for
        // questions with >16 haystack sessions, which is the common
        // case in LongMemEval-S). Each input is also truncated to
        // `EMBED_TOKEN_BUDGET` because text-embedding-3-large rejects
        // > 8192-token inputs with HTTP 400 — about 5% of LongMemEval-S
        // sessions blow that limit.
        const EMBED_TOKEN_BUDGET: usize = 7500;
        let texts: Vec<String> = session_docs
            .iter()
            .map(|(_, t)| truncate_to_token_budget(t, EMBED_TOKEN_BUDGET, 0.5, 0.45).into_owned())
            .collect();
        let mut embeddings: Vec<Vec<f32>> = if cli.lexical_only {
            // For the lexical-only path, populate with zero vectors so
            // search_by_embedding returns empty (norm=0 short-circuit
            // in InMemoryStorage::search_by_embedding).
            vec![vec![0.0; embedder.dimensions()]; texts.len()]
        } else {
            const EMBED_BATCH: usize = 16;
            let mut out: Vec<Vec<f32>> = Vec::with_capacity(texts.len());
            for chunk in texts.chunks(EMBED_BATCH) {
                let batch: Vec<String> = chunk.to_vec();
                out.extend(embedder.embed(batch).await?);
            }
            out
        };

        for ((sid, content), embedding) in session_docs.iter().zip(embeddings.drain(..)) {
            let mut m = Memory::new(scope.clone(), content.clone());
            m.tags = vec![sid.clone()];
            m.embedding = Some(embedding);
            storage.save(m).await?;
        }

        let cfg_with_limit = RetrieveConfig {
            limit: max_k,
            ..cfg.clone()
        };
        let results = retrieve_hybrid(
            &storage,
            &embedder,
            &scope,
            &entry.question,
            &cfg_with_limit,
        )
        .await?;

        // Map memories back to session_ids via tag[0]. Deduplicate
        // session_ids in rank order so a session that surfaces twice
        // (lexical + vector) doesn't double-count.
        let mut seen_sessions: Vec<String> = Vec::with_capacity(results.len());
        for (m, _score) in &results {
            if let Some(sid) = m.tags.first()
                && !seen_sessions.contains(sid)
            {
                seen_sessions.push(sid.clone());
            }
        }

        let answer_sids: std::collections::HashSet<&String> =
            entry.answer_session_ids.iter().collect();
        for k in &ks {
            let top_k: std::collections::HashSet<&String> = seen_sessions.iter().take(*k).collect();
            let recall_any: f64 = if answer_sids.iter().any(|a| top_k.contains(a)) {
                1.0
            } else {
                0.0
            };
            let recall_all: f64 = if answer_sids.iter().all(|a| top_k.contains(a)) {
                1.0
            } else {
                0.0
            };
            let ndcg = ndcg_at_k(&seen_sessions, &entry.answer_session_ids, *k);

            overall
                .get_mut(k)
                .unwrap()
                .add(recall_any, recall_all, ndcg);
            per_type
                .entry(entry.question_type.clone())
                .or_default()
                .entry(*k)
                .or_default()
                .add(recall_any, recall_all, ndcg);
        }

        if (i + 1) % 10 == 0 || i + 1 == entries.len() {
            eprintln!(
                "  Progress {}/{} elapsed={:.1}s",
                i + 1,
                entries.len(),
                start.elapsed().as_secs_f64()
            );
        }
    }

    // -----------------------------------------------------------------
    // Print results
    // -----------------------------------------------------------------
    println!("\nLongMemEval — overall (n={})", entries.len());
    println!("  K |  R@K  |  NDCG@K");
    println!("  --+-------+--------");
    for k in &ks {
        let b = &overall[k];
        println!(
            "  {:>2} | {:>5.3} | {:>6.3}",
            k,
            b.mean_recall_any(),
            b.mean_ndcg()
        );
    }

    println!("\nPer question_type:");
    let mut types: Vec<&String> = per_type.keys().collect();
    types.sort();
    for t in types {
        let buckets = &per_type[t];
        let r5 = buckets
            .get(&5)
            .map(MetricBucket::mean_recall_any)
            .unwrap_or(0.0);
        let r10 = buckets
            .get(&10)
            .map(MetricBucket::mean_recall_any)
            .unwrap_or(0.0);
        let n = buckets.get(&5).map(|b| b.n).unwrap_or(0);
        println!("  {:<32} n={:>3}  R@5={:.3}  R@10={:.3}", t, n, r5, r10);
    }

    eprintln!(
        "\nDone in {:.1}s — embedder={}",
        start.elapsed().as_secs_f64(),
        if cli.lexical_only {
            "lexical-only (BM25)"
        } else {
            "AzureOpenAI"
        }
    );

    Ok(())
}

// -----------------------------------------------------------------
// CLI
// -----------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum SubsetChoice {
    Dev,
    HeldOut,
    All,
}

struct Cli {
    data: PathBuf,
    split: PathBuf,
    subset: SubsetChoice,
    limit: Option<usize>,
    lexical_only: bool,
    /// LME-B tuning knobs. Overrides `RetrieveConfig::default()`.
    rrf_k: Option<f64>,
    rrf_weight: Option<f64>,
    cosine_weight: Option<f64>,
    candidate_multiplier: Option<usize>,
}

impl Cli {
    fn parse(args: Vec<String>) -> Result<Self, Box<dyn Error>> {
        let mut data: Option<PathBuf> = None;
        let mut split: Option<PathBuf> = Some(PathBuf::from("benchmarks/lme_split_50_450.json"));
        let mut subset = SubsetChoice::Dev;
        let mut limit: Option<usize> = None;
        let mut lexical_only = false;
        let mut rrf_k: Option<f64> = None;
        let mut rrf_weight: Option<f64> = None;
        let mut cosine_weight: Option<f64> = None;
        let mut candidate_multiplier: Option<usize> = None;

        let mut iter = args.into_iter();
        while let Some(a) = iter.next() {
            match a.as_str() {
                "--data" => {
                    data = Some(iter.next().ok_or("--data requires a path")?.into());
                }
                "--split" => {
                    split = Some(iter.next().ok_or("--split requires a path")?.into());
                }
                "--subset" => {
                    subset = match iter.next().as_deref() {
                        Some("dev") => SubsetChoice::Dev,
                        Some("held-out") | Some("held_out") => SubsetChoice::HeldOut,
                        Some("all") => SubsetChoice::All,
                        other => return Err(format!("--subset: {other:?}").into()),
                    };
                }
                "--limit" => {
                    limit = Some(iter.next().ok_or("--limit requires a number")?.parse()?);
                }
                "--lexical-only" => {
                    lexical_only = true;
                }
                "--rrf-k" => {
                    rrf_k = Some(iter.next().ok_or("--rrf-k requires a number")?.parse()?);
                }
                "--rrf-weight" => {
                    rrf_weight = Some(
                        iter.next()
                            .ok_or("--rrf-weight requires a number")?
                            .parse()?,
                    );
                }
                "--cosine-weight" => {
                    cosine_weight = Some(
                        iter.next()
                            .ok_or("--cosine-weight requires a number")?
                            .parse()?,
                    );
                }
                "--candidate-multiplier" => {
                    candidate_multiplier = Some(
                        iter.next()
                            .ok_or("--candidate-multiplier requires a number")?
                            .parse()?,
                    );
                }
                "-h" | "--help" => {
                    println!("{}", USAGE);
                    std::process::exit(0);
                }
                other => return Err(format!("unknown arg: {other}").into()),
            }
        }

        Ok(Self {
            data: data.ok_or("--data <path> is required")?,
            split: split.unwrap(),
            subset,
            limit,
            lexical_only,
            rrf_k,
            rrf_weight,
            cosine_weight,
            candidate_multiplier,
        })
    }
}

const USAGE: &str = "\
Usage: longmemeval --data <path> [options]

Options:
  --data <PATH>        Path to longmemeval_s_cleaned.json [required]
  --split <PATH>       Path to dev/held_out split JSON
                       [default: benchmarks/lme_split_50_450.json]
  --subset <CHOICE>    dev | held-out | all [default: dev]
  --limit <N>          Cap to first N entries (after subset filter)
  --lexical-only       Skip embedder, run BM25-only (LME-A scaffold path)
  --rrf-k <F>              Override RetrieveConfig.rrf_k [default: 60]
  --rrf-weight <F>         Override RetrieveConfig.rrf_weight [default: 0.7]
  --cosine-weight <F>      Override RetrieveConfig.cosine_weight [default: 0.3]
  --candidate-multiplier <N>  Override RetrieveConfig.candidate_multiplier [default: 3]
  -h, --help           Show this help and exit
";

// -----------------------------------------------------------------
// Embedder switch: AzureOpenAIEmbedder | MockEmbedder. A small enum
// implementing `Embedder` lets the harness pick at CLI parse time
// without monomorphizing the entire main function twice. AFIT-using
// traits cannot be made into trait objects directly, hence the enum
// rather than `Box<dyn Embedder>`.
// -----------------------------------------------------------------

enum LocalEmbedder {
    Azure(AzureOpenAIEmbedder),
    Mock(MockEmbedder),
}

impl Embedder for LocalEmbedder {
    async fn embed(
        &self,
        texts: Vec<String>,
    ) -> agentgc::llm::embedder::Result<Vec<Vec<f32>>> {
        match self {
            LocalEmbedder::Azure(e) => e.embed(texts).await,
            LocalEmbedder::Mock(e) => e.embed(texts).await,
        }
    }

    fn dimensions(&self) -> usize {
        match self {
            LocalEmbedder::Azure(e) => e.dimensions(),
            LocalEmbedder::Mock(e) => e.dimensions(),
        }
    }
}

/// Build an `AzureOpenAIEmbedder` from the standard four env vars.
/// Mirrors the `validation_suite.rs` env pattern so users only need
/// one set of secrets across our test/benchmark tooling.
fn azure_embedder_from_env() -> Result<AzureOpenAIEmbedder, Box<dyn Error>> {
    let api_key = env::var("AZURE_EMBEDDING_API_KEY")
        .map_err(|_| "AZURE_EMBEDDING_API_KEY env var not set")?;
    let endpoint = env::var("AZURE_EMBEDDING_ENDPOINT")
        .map_err(|_| "AZURE_EMBEDDING_ENDPOINT env var not set")?;
    let deployment = env::var("AZURE_EMBEDDING_DEPLOYMENT")
        .map_err(|_| "AZURE_EMBEDDING_DEPLOYMENT env var not set")?;
    let api_version = env::var("AZURE_EMBEDDING_API_VERSION")
        .map_err(|_| "AZURE_EMBEDDING_API_VERSION env var not set")?;
    // Default to text-embedding-3-large dimensions (3072). Override
    // via `AZURE_EMBEDDING_DIMENSIONS` for non-default deployments.
    let dimensions = env::var("AZURE_EMBEDDING_DIMENSIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3072);
    Ok(AzureOpenAIEmbedder::new(
        api_key,
        endpoint,
        deployment,
        api_version,
        dimensions,
    ))
}

// -----------------------------------------------------------------
// Metrics
// -----------------------------------------------------------------

fn ndcg_at_k(rankings: &[String], correct: &[String], k: usize) -> f64 {
    let correct: std::collections::HashSet<&String> = correct.iter().collect();
    let dcg: f64 = rankings
        .iter()
        .take(k)
        .enumerate()
        .map(|(i, sid)| {
            let rel: f64 = if correct.contains(sid) { 1.0 } else { 0.0 };
            rel / ((i + 2) as f64).log2()
        })
        .sum();
    let ideal: f64 = (0..correct.len().min(k))
        .map(|i| 1.0 / ((i + 2) as f64).log2())
        .sum();
    if ideal == 0.0 { 0.0 } else { dcg / ideal }
}
