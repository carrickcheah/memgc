//! Real-user validation harness — measures the metrics the README
//! actually claims: **dollars saved** (don't bankrupt you) and
//! **time saved** (don't hallucinate from bloat). Compression is just
//! a proxy.
//!
//! For each text-agent scenario, the harness:
//! 1. Counts input tokens (tiktoken cl100k_base)
//! 2. Calls consolidate() against live Azure gpt-5.5
//! 3. Counts output tokens + measures latency
//! 4. Projects cost over a 100-turn agent loop with vs without AgentGC
//!
//! Reads the same four AZURE_OPENAI_* env vars as `azure_smoke`. Run with:
//!     cargo run --example validation_suite -p agentgc-core
//!
//! Writes a markdown report to `target/validation_<timestamp>.md`.

use agentgc_core::AgentGC;
use agentgc_core::llm::AzureOpenAIClient;
use agentgc_core::storage::SqliteStorage;
use agentgc_core::tokenize::count_tokens;
use chrono::Utc;
use std::time::Instant;

/// gpt-5.5 pricing per million tokens. Sourced from OpenAI's published
/// API pricing (May 2026): $5/M input, $30/M output.
/// Azure rates may differ slightly per enterprise agreement; verify
/// against your billing portal. The *direction* of savings doesn't
/// change with small price perturbations.
const INPUT_USD_PER_MTOK: f64 = 5.0;
const OUTPUT_USD_PER_MTOK: f64 = 30.0;

/// Number of turns to project for the cost-over-time scenario.
const PROJECTION_TURNS: usize = 100;
/// How often AgentGC's `consolidate()` runs in the projection (every N turns).
const CONSOLIDATE_EVERY: usize = 10;

/// Cache-trap projection knobs (the README's actual claim).
/// Anthropic-style prompt caching: cached tokens cost 10% of normal.
const CACHE_DISCOUNT: f64 = 0.10;
/// How often the agent mutates early prompt state, breaking the cache.
/// Autonomous agents: ~30% (mutate Status / variables most turns).
/// Append-only chats: ~5% (rarely mutate prefix).
const MUTATION_RATE: f64 = 0.30;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api_key = std::env::var("AZURE_OPENAI_API_KEY")?;
    let endpoint = std::env::var("AZURE_OPENAI_ENDPOINT")?;
    let deployment = std::env::var("AZURE_OPENAI_DEPLOYMENT")?;
    let api_version = std::env::var("AZURE_OPENAI_API_VERSION")?;

    let llm = AzureOpenAIClient::new(api_key, endpoint, &deployment, api_version);
    let storage = SqliteStorage::open("sqlite::memory:").await?;
    let gc = AgentGC::new(storage, llm, &deployment);

    let scenarios = scenarios();
    let mut report = String::new();
    report.push_str(&format!(
        "# AgentGC validation — {} text-agent scenarios\n\n\
         Generated: {}\nModel: {}\n\
         Pricing assumption: ${INPUT_USD_PER_MTOK}/M input, ${OUTPUT_USD_PER_MTOK}/M output\n\
         Projection: {PROJECTION_TURNS} turns, consolidate every {CONSOLIDATE_EVERY}\n\n---\n\n",
        scenarios.len(),
        Utc::now().to_rfc3339(),
        deployment
    ));

    let mut summary: Vec<Row> = Vec::new();

    for (i, scenario) in scenarios.iter().enumerate() {
        let input_tokens = count_tokens(scenario.payload);
        println!(
            "[{}/{}] {} — {} input tokens",
            i + 1,
            scenarios.len(),
            scenario.name,
            input_tokens
        );

        let start = Instant::now();
        let result = gc.consolidate(scenario.agent_id, scenario.payload).await;
        let latency = start.elapsed();

        let outcome = match result {
            Ok(state) => {
                let yaml = serde_yml::to_string(&state)?;
                let output_tokens = count_tokens(&yaml);
                Some(Outcome {
                    yaml,
                    output_tokens,
                    latency_ms: latency.as_millis(),
                })
            }
            Err(e) => {
                report.push_str(&format!(
                    "## {}. {}\n\n❌ FAILED: `{e}`\n\n---\n\n",
                    i + 1,
                    scenario.name
                ));
                None
            }
        };

        let Some(outcome) = outcome else { continue };

        // Cost math.
        let input_cost = (input_tokens as f64) * INPUT_USD_PER_MTOK / 1_000_000.0;
        let output_cost = (outcome.output_tokens as f64) * OUTPUT_USD_PER_MTOK / 1_000_000.0;
        let consolidate_cost = input_cost + output_cost;

        // Projection: 100 turns of an agent loop where input keeps growing.
        // Naive: turn N sends N copies of the average payload (a worst-case
        // stand-in for "history grows"). Approximation: total tokens ≈
        // input_tokens × N × (N+1) / 2.
        let naive_total_input_tokens = input_tokens * PROJECTION_TURNS * (PROJECTION_TURNS + 1) / 2;
        let naive_total_cost = (naive_total_input_tokens as f64) * INPUT_USD_PER_MTOK / 1_000_000.0;

        // AgentGC: turn N sends a constant ~output_tokens (the compressed
        // state). Plus a consolidate every N turns (cost = consolidate_cost).
        let consolidations = PROJECTION_TURNS / CONSOLIDATE_EVERY;
        let gc_per_turn_tokens = outcome.output_tokens;
        let gc_total_input_tokens = gc_per_turn_tokens * PROJECTION_TURNS;
        let gc_input_cost = (gc_total_input_tokens as f64) * INPUT_USD_PER_MTOK / 1_000_000.0;
        let gc_consolidate_cost = consolidate_cost * (consolidations as f64);
        let gc_total_cost = gc_input_cost + gc_consolidate_cost;

        let savings = naive_total_cost - gc_total_cost;
        let savings_ratio = naive_total_cost / gc_total_cost;

        // ─── Cache-trap projection (the README's actual claim) ───
        //
        // Effective cost rate per turn under prompt caching:
        //   E = mutation_rate × 1.0 + (1 - mutation_rate) × cache_discount
        //
        // Without AgentGC: prompt size stays at the full transcript size
        // each turn (assume the agent has reached steady state).
        // With AgentGC: prompt size = the compressed state.
        let effective_rate = MUTATION_RATE + (1.0 - MUTATION_RATE) * CACHE_DISCOUNT;

        let cache_naive_per_turn_tokens = (input_tokens as f64) * effective_rate;
        let cache_naive_total_tokens = cache_naive_per_turn_tokens * (PROJECTION_TURNS as f64);
        let cache_naive_cost = cache_naive_total_tokens * INPUT_USD_PER_MTOK / 1_000_000.0;

        let cache_gc_per_turn_tokens = (outcome.output_tokens as f64) * effective_rate;
        let cache_gc_total_tokens = cache_gc_per_turn_tokens * (PROJECTION_TURNS as f64);
        let cache_gc_input_cost = cache_gc_total_tokens * INPUT_USD_PER_MTOK / 1_000_000.0;
        let cache_gc_total_cost = cache_gc_input_cost + gc_consolidate_cost;

        let cache_savings = cache_naive_cost - cache_gc_total_cost;
        let cache_savings_ratio = cache_naive_cost / cache_gc_total_cost;

        summary.push(Row {
            name: scenario.name.to_string(),
            input_tokens,
            output_tokens: outcome.output_tokens,
            latency_ms: outcome.latency_ms,
            naive_total_cost,
            gc_total_cost,
            savings,
            savings_ratio,
            cache_naive_cost,
            cache_gc_total_cost,
            cache_savings,
            cache_savings_ratio,
        });

        // Detailed section
        report.push_str(&format!(
            "## {}. {}\n\n{}\n\n",
            i + 1,
            scenario.name,
            scenario.description
        ));
        report.push_str(&format!(
            "**Per-call metrics** \n\
             - Input: {input_tokens} tokens (≈ ${input_cost:.4})\n\
             - Output: {} tokens (≈ ${output_cost:.4})\n\
             - Latency: {} ms\n\
             - Compression: {:.2}× \n\n",
            outcome.output_tokens,
            outcome.latency_ms,
            input_tokens as f64 / outcome.output_tokens.max(1) as f64
        ));
        report.push_str(&format!(
            "**Cost projection — history grows** ({PROJECTION_TURNS} turns, prompt grows linearly)\n\
             - Without AgentGC: ${naive_total_cost:.2}\n\
             - With AgentGC (consolidate every {CONSOLIDATE_EVERY}): ${gc_total_cost:.2}\n\
             - **Savings: ${savings:.2} ({savings_ratio:.1}× cheaper)**\n\n"
        ));
        report.push_str(&format!(
            "**Cost projection — cache-trap** ({PROJECTION_TURNS} turns, steady-state prompt, mutation rate {:.0}%, cache discount {:.0}%)\n\
             - Without AgentGC: ${cache_naive_cost:.4}\n\
             - With AgentGC: ${cache_gc_total_cost:.4}\n\
             - **Savings: ${cache_savings:.4} ({cache_savings_ratio:.1}× cheaper)**\n\n",
            MUTATION_RATE * 100.0,
            CACHE_DISCOUNT * 100.0
        ));
        report.push_str("**Output AgentState**:\n```yaml\n");
        report.push_str(&outcome.yaml);
        report.push_str("```\n\n---\n\n");

        println!(
            "    ✅ in={input_tokens}t  out={}t  lat={}ms  100-turn save: ${savings:.2} ({savings_ratio:.1}×)",
            outcome.output_tokens, outcome.latency_ms
        );
    }

    // Summary tables — both projection models side-by-side
    report.push_str("## Summary — history-growth projection\n\n");
    report.push_str(
        "Models the case where conversation history accumulates turn-by-turn.\n\
                    Worst case for the naive approach. Best case for AgentGC.\n\n",
    );
    report.push_str("| Scenario | In tok | Out tok | Latency | Without GC | With GC | Savings |\n");
    report.push_str("|---|---|---|---|---|---|---|\n");
    for row in &summary {
        report.push_str(&format!(
            "| {} | {} | {} | {} ms | ${:.2} | ${:.2} | **{:.1}×** |\n",
            row.name,
            row.input_tokens,
            row.output_tokens,
            row.latency_ms,
            row.naive_total_cost,
            row.gc_total_cost,
            row.savings_ratio
        ));
    }

    let total_savings: f64 = summary.iter().map(|r| r.savings).sum();
    let avg_ratio: f64 =
        summary.iter().map(|r| r.savings_ratio).sum::<f64>() / summary.len() as f64;
    report.push_str(&format!(
        "\n**Aggregate (history grows): ${total_savings:.2} saved, {avg_ratio:.1}× cheaper avg over 100 turns.**\n\n"
    ));

    report.push_str("## Summary — cache-trap projection (the README's claim)\n\n");
    report.push_str(&format!(
        "Models a steady-state prompt with prompt caching enabled at {:.0}% cache discount,\n\
         where the agent mutates early state {:.0}% of turns (autonomous agents typical).\n\
         AgentGC's small prompt makes cache invalidation cheap.\n\n",
        CACHE_DISCOUNT * 100.0,
        MUTATION_RATE * 100.0
    ));
    report.push_str("| Scenario | In tok | Out tok | Without GC | With GC | Savings |\n");
    report.push_str("|---|---|---|---|---|---|\n");
    for row in &summary {
        report.push_str(&format!(
            "| {} | {} | {} | ${:.4} | ${:.4} | **{:.1}×** |\n",
            row.name,
            row.input_tokens,
            row.output_tokens,
            row.cache_naive_cost,
            row.cache_gc_total_cost,
            row.cache_savings_ratio
        ));
    }
    let cache_total_savings: f64 = summary.iter().map(|r| r.cache_savings).sum();
    let cache_avg_ratio: f64 =
        summary.iter().map(|r| r.cache_savings_ratio).sum::<f64>() / summary.len() as f64;
    report.push_str(&format!(
        "\n**Aggregate (cache-trap): ${cache_total_savings:.4} saved, {cache_avg_ratio:.1}× cheaper avg over 100 turns.**\n\n"
    ));

    let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
    let path = format!("target/validation_{timestamp}.md");
    std::fs::write(&path, &report)?;

    println!("\n{}", "─".repeat(60));
    println!("Wrote full report to {path}");
    println!(
        "history-growth model: ${total_savings:.2} saved across {} scenarios ({avg_ratio:.1}× cheaper avg)",
        summary.len()
    );
    println!(
        "cache-trap model:     ${cache_total_savings:.4} saved across {} scenarios ({cache_avg_ratio:.1}× cheaper avg)",
        summary.len()
    );
    println!("{}", "─".repeat(60));
    Ok(())
}

struct Outcome {
    yaml: String,
    output_tokens: usize,
    latency_ms: u128,
}

struct Row {
    name: String,
    input_tokens: usize,
    output_tokens: usize,
    latency_ms: u128,
    naive_total_cost: f64,
    gc_total_cost: f64,
    savings: f64,
    savings_ratio: f64,
    cache_naive_cost: f64,
    cache_gc_total_cost: f64,
    cache_savings: f64,
    cache_savings_ratio: f64,
}

struct Scenario {
    name: &'static str,
    description: &'static str,
    agent_id: &'static str,
    payload: &'static str,
}

fn scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "Autonomous coding agent — bugfix loop",
            description: "Devin/Claude-Code-style agent fixing a Rust compile error. Multiple edit/run/error \
                 cycles, finally green tests. The kind of trace that bankrupts you without compression.",
            agent_id: "coder-bot",
            payload: r#"
USER: please fix the failing test in src/storage/sqlite.rs
LLM tool_call read_file { path: "src/storage/sqlite.rs" }
[read_file: 4231 bytes returned]
LLM tool_call run_tests { filter: "sqlite" }
[run_tests: FAIL — error[E0277]: the trait bound `Uuid: FromSql<Sqlite>` is not satisfied]
LLM tool_call read_file { path: "Cargo.toml" }
[read_file: 1024 bytes returned]
ASSISTANT (thinking): the uuid feature for sqlx isn't enabled. Need to add it.
LLM tool_call edit_file { path: "Cargo.toml", patch: "+ \"uuid\"," }
LLM tool_call run_tests { filter: "sqlite" }
[run_tests: FAIL — same error]
LLM tool_call read_file { path: "Cargo.toml" }
[file unchanged — bash escape issue with the patch]
LLM tool_call edit_file (retry with proper escaping)
LLM tool_call run_tests
[run_tests: COMPILE OK, 14 passed]
LLM tool_call git_diff
LLM tool_call git_commit { message: "fix: enable sqlx uuid feature" }
[heartbeat] 2026-05-04T11:42:00Z
ASSISTANT: Fixed and committed. The sqlx uuid feature was missing from Cargo.toml.
"#,
        },
        Scenario {
            name: "Customer support — multi-turn refund",
            description: "Support agent walking a customer through a refund. Multiple back-and-forth, \
                 hits policy edge case, escalates to human. Real CS transcripts have lots of noise.",
            agent_id: "support-bot",
            payload: r#"
USER: hi I need a refund on order #44231
ASSISTANT: I can help with that. Could you confirm the email on the order?
USER: alice@example.com
LLM tool_call lookup_order { order_id: "44231", email: "alice@example.com" }
[lookup_order: order found, status=delivered, total=$249.00, delivered=2026-04-28]
ASSISTANT: I see the order — delivered April 28. What's the reason for the refund?
USER: the headphones don't fit my ears
LLM tool_call lookup_policy { product_category: "electronics", condition: "size-fit" }
[lookup_policy: 30-day return window, customer pays return shipping, 15% restocking fee]
ASSISTANT: Per our policy, I can offer a refund minus a 15% restocking fee ($37.35 deduction) and you'd cover return shipping (~$8). Net refund: $203.65. Want me to proceed?
USER: that's BS, I'm gonna leave a bad review
ASSISTANT: I hear you — let me see if there's anything I can do. One moment.
LLM tool_call escalate { reason: "customer dissatisfaction with restocking fee", order_id: "44231" }
[escalate: assigned to human agent T. Williams, ETA 4 minutes]
ASSISTANT: I've passed this to a senior agent who can review fee waivers — they'll be with you in about 4 minutes.
USER: fine
[heartbeat] 2026-05-04T13:21:00Z agent=main waiting=true
"#,
        },
        Scenario {
            name: "Research agent — multi-source synthesis",
            description: "Agent answering 'compare Rust vs Go for backend services' by fetching multiple \
                 web pages and synthesizing. Lots of tool noise, useful end product.",
            agent_id: "research-bot",
            payload: r#"
USER: compare Rust vs Go for backend services
LLM tool_call web_search { query: "Rust vs Go backend services 2026" }
[web_search: 10 results in 0.8s]
LLM tool_call fetch_url { url: "https://example.com/rust-vs-go-2026" }
[fetch_url: 14k chars returned]
LLM tool_call fetch_url { url: "https://example.com/discord-tech-stack" }
[fetch_url: 8k chars returned]
LLM tool_call fetch_url { url: "https://example.com/dropbox-rust-migration" }
[fetch_url: 11k chars returned, partial — paywall after first page]
LLM tool_call web_search { query: "Go goroutines vs Tokio benchmarks" }
[web_search: 8 results]
LLM tool_call fetch_url { url: "https://example.com/tokio-vs-goroutines" }
[fetch_url: 6k chars]
ASSISTANT: Synthesis: Rust wins on memory safety and CPU-bound throughput; Go wins on
build times and onboarding speed. Use Rust for: high-throughput services where bugs
are expensive (Discord, Dropbox migration). Use Go for: services where team velocity
beats raw perf (most CRUD APIs). Both have first-class HTTP and gRPC support. The
goroutines-vs-Tokio benchmarks show Tokio ~20% faster on raw I/O at the cost of
significantly more boilerplate.
[heartbeat] 2026-05-04T15:00:00Z
USER: thanks, can you save this as a doc?
LLM tool_call write_file { path: "rust-vs-go-summary.md", content: "..." }
"#,
        },
        Scenario {
            name: "Personal assistant — schedule + reminder",
            description: "Multi-day schedule planning: lookup calendar, propose times, confirm, set reminder. \
                 Mostly tool-call noise, the durable facts are tiny.",
            agent_id: "assistant-bot",
            payload: r#"
USER: I need to schedule a dentist appointment for next week
LLM tool_call calendar_lookup { range: "next_week" }
[calendar_lookup: 3 free slots returned]
ASSISTANT: You have these openings:
- Mon May 11 at 10am
- Wed May 13 at 2pm
- Fri May 15 at 9am
USER: Wednesday is fine
LLM tool_call calendar_create_event {
  title: "Dentist appointment",
  start: "2026-05-13T14:00:00",
  duration_minutes: 60,
}
[calendar_create_event: event created, id=evt-9f3a2b]
ASSISTANT: Booked Wed May 13, 2pm.
USER: also remind me the day before
LLM tool_call reminder_set {
  message: "Dentist appointment tomorrow at 2pm",
  trigger: "2026-05-12T18:00:00",
}
[reminder_set: id=rem-7c1d44]
ASSISTANT: Reminder set for Tuesday at 6pm.
[heartbeat] 2026-05-04T16:30:00Z agent=main reminders_active=1
USER: cool, what's on my calendar today otherwise?
LLM tool_call calendar_lookup { range: "today" }
[calendar_lookup: 0 events]
ASSISTANT: Nothing else on the calendar today.
USER: ok thanks
"#,
        },
    ]
}
