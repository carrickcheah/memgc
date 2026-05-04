//! Real-user-validation harness — runs `consolidate()` against five
//! realistic agent transcript scenarios and writes a markdown report.
//!
//! Reads the same four AZURE_OPENAI_* env vars as `azure_smoke`. Run with:
//!     cargo run --example validation_suite -p agentgc-core
//!
//! Output: prints summary to stdout and writes the full report to
//! `target/validation_<timestamp>.md` so it can be reviewed offline.

use agentgc_core::AgentGC;
use agentgc_core::llm::AzureOpenAIClient;
use agentgc_core::storage::SqliteStorage;
use chrono::Utc;
use std::time::Instant;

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
        "# AgentGC validation — {} scenarios\n\nGenerated: {}\nModel: {}\n\n---\n\n",
        scenarios.len(),
        Utc::now().to_rfc3339(),
        deployment
    ));

    let mut summary_rows: Vec<(String, usize, usize, f64, u128)> = Vec::new();

    for (i, scenario) in scenarios.iter().enumerate() {
        println!(
            "[{}/{}] {} — running consolidate ({} bytes input)...",
            i + 1,
            scenarios.len(),
            scenario.name,
            scenario.payload.len()
        );

        let start = Instant::now();
        let result = gc.consolidate(scenario.agent_id, scenario.payload).await;
        let elapsed = start.elapsed();

        let (yaml_chars, yaml, err): (usize, String, Option<String>) = match result {
            Ok(state) => {
                let yaml = serde_yml::to_string(&state)?;
                (yaml.len(), yaml, None)
            }
            Err(e) => (0, String::new(), Some(e.to_string())),
        };

        let input_chars = scenario.payload.len();
        let ratio = if yaml_chars > 0 {
            input_chars as f64 / yaml_chars as f64
        } else {
            0.0
        };

        summary_rows.push((
            scenario.name.to_string(),
            input_chars,
            yaml_chars,
            ratio,
            elapsed.as_millis(),
        ));

        report.push_str(&format!("## {}. {}\n\n", i + 1, scenario.name));
        report.push_str(&format!("**Description**: {}\n\n", scenario.description));
        report.push_str(&format!("**Input**: {input_chars} bytes\n"));
        report.push_str(&format!("**Output**: {yaml_chars} bytes\n"));
        report.push_str(&format!("**Compression**: {ratio:.2}x\n"));
        report.push_str(&format!("**Latency**: {} ms\n\n", elapsed.as_millis()));

        if let Some(err) = err {
            report.push_str(&format!("**❌ FAILED**:\n```\n{err}\n```\n\n"));
            println!("    ❌ {err}");
        } else {
            report.push_str("**Output AgentState**:\n```yaml\n");
            report.push_str(&yaml);
            report.push_str("```\n\n");
            println!(
                "    ✅ {input_chars}B → {yaml_chars}B ({ratio:.2}x, {} ms)",
                elapsed.as_millis()
            );
        }
        report.push_str("---\n\n");
    }

    // Summary table
    report.push_str("## Summary\n\n| Scenario | Input | Output | Compression | Latency |\n");
    report.push_str("|---|---|---|---|---|\n");
    for (name, ic, oc, r, ms) in &summary_rows {
        report.push_str(&format!(
            "| {name} | {ic} B | {oc} B | {r:.2}x | {ms} ms |\n"
        ));
    }

    let avg_compression: f64 =
        summary_rows.iter().map(|(_, _, _, r, _)| r).sum::<f64>() / summary_rows.len() as f64;
    let total_input: usize = summary_rows.iter().map(|(_, i, _, _, _)| i).sum();
    let total_output: usize = summary_rows.iter().map(|(_, _, o, _, _)| o).sum();

    report.push_str(&format!(
        "\n**Aggregate**: {total_input} B input → {total_output} B output, mean compression {:.2}x, {:.1}x overall.\n",
        avg_compression,
        total_input as f64 / total_output.max(1) as f64
    ));

    // Write to file
    let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
    let path = format!("target/validation_{timestamp}.md");
    std::fs::write(&path, &report)?;

    println!("\n{}", "─".repeat(60));
    println!(
        "Wrote full report to {path}\nMean compression: {avg_compression:.2}x across {} scenarios",
        scenarios.len()
    );
    println!("{}", "─".repeat(60));

    Ok(())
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
            name: "Image-generation iteration loop",
            description: "User iterating on an image generation: changes color, location, refuses NSFW. \
                 Mimics the kind of Clawagen/OpenClaw transcript the user pasted earlier in the \
                 AgentGC design conversation.",
            agent_id: "image-bot",
            payload: r#"
[heartbeat] 2026-05-04T08:00:00Z agent=main sessions=1
USER: generate a photorealistic image of a fictional pop singer
LLM tool_call help_search { intent: "fictional adult pop singer image", limit: 3 }
[help_search internal: tokenize → fts_personal → embed → vec_catalog → fts_catalog → rrf_inner → rrf_outer]
LLM tool_call image_generate {
  prompt: "Photorealistic fashion editorial of a fictional adult blonde pop singer..."
}
[image_generate: 2.4s, 1024x1024, model=dall-e-3]
ASSISTANT: Done — image rendered.
[heartbeat] 2026-05-04T08:01:00Z
USER: change the bikini to triangle pink
LLM tool_call help_search { intent: "pink triangle bikini variant" }
[help_search internal: 7-step pipeline]
LLM tool_call image_generate { prompt: "...pink triangle bikini..." }
[heartbeat] 2026-05-04T08:02:00Z
ASSISTANT: Updated.
USER: change location to a church, same model
LLM tool_call help_search { intent: "church setting, same model" }
[heartbeat] 2026-05-04T08:03:00Z
USER: cover the top, but show more skin elsewhere
ASSISTANT: I can't make it more sexually revealing. Safe alternatives:
  - pink bikini, fully covered, fashion editorial
  - silhouette / artistic but covered
USER: ok forget it, generate a golden retriever puppy instead
LLM tool_call image_generate { prompt: "Golden retriever puppy on grass, soft daylight" }
[heartbeat] 2026-05-04T08:04:00Z
ASSISTANT: Done.
USER: make it a Labrador instead
"#,
        },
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
LLM tool_call edit_file {
  path: "Cargo.toml",
  patch: "+ \"uuid\","
}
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
