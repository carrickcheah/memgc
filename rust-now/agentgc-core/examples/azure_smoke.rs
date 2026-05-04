//! End-to-end smoke test against a real Azure OpenAI deployment.
//!
//! Reads four env vars (set them before running):
//!   AZURE_OPENAI_API_KEY
//!   AZURE_OPENAI_ENDPOINT       e.g. https://x.cognitiveservices.azure.com
//!   AZURE_OPENAI_DEPLOYMENT     e.g. gpt-5.5
//!   AZURE_OPENAI_API_VERSION    e.g. 2025-04-01-preview
//!
//! Run with:
//!     cargo run --example azure_smoke
//!
//! Exercises extract → retrieve → consolidate against the live model.
//! Costs a small handful of cents per run.

use agentgc_core::AgentGC;
use agentgc_core::llm::AzureOpenAIClient;
use agentgc_core::storage::SqliteStorage;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api_key = std::env::var("AZURE_OPENAI_API_KEY")?;
    let endpoint = std::env::var("AZURE_OPENAI_ENDPOINT")?;
    let deployment = std::env::var("AZURE_OPENAI_DEPLOYMENT")?;
    let api_version = std::env::var("AZURE_OPENAI_API_VERSION")?;

    let llm = AzureOpenAIClient::new(api_key, endpoint, &deployment, api_version);
    let storage = SqliteStorage::open("sqlite::memory:").await?;
    let gc = AgentGC::new(storage, llm, &deployment);

    let scope = "smoke:user-alice";
    let banner = "─".repeat(60);

    // ---------------------------------------------------------------
    // 1. extract — distill three messages into Memory rows
    // ---------------------------------------------------------------
    println!("{banner}");
    println!("EXTRACT — distill 3 messages into Memory rows");
    println!("{banner}");

    let messages = [
        "I really prefer dark mode in every app I use.",
        "ok thanks",
        "My birthday is March 12 and I love spicy Thai food.",
    ];

    for msg in messages {
        println!("\n  input : {msg}");
        match gc.extract(scope, msg).await {
            Ok(Some(memory)) => println!("  saved : {}", memory.content),
            Ok(None) => println!("  saved : (SKIP — non-durable)"),
            Err(e) => println!("  ERROR : {e}"),
        }
    }

    // ---------------------------------------------------------------
    // 2. retrieve — query by keyword
    // ---------------------------------------------------------------
    println!("\n{banner}");
    println!("RETRIEVE — query by keyword");
    println!("{banner}");

    for query in ["dark", "birthday", "thai food"] {
        let hits = gc.retrieve(scope, query, 10).await?;
        println!("\n  query  : {query:?}");
        println!("  hits   : {}", hits.len());
        for hit in hits {
            println!("           - {}", hit.content);
        }
    }

    // ---------------------------------------------------------------
    // 3. consolidate — compress a noisy agent log into AgentState
    // ---------------------------------------------------------------
    println!("\n{banner}");
    println!("CONSOLIDATE — compress noisy log → dense YAML");
    println!("{banner}");

    let noisy_log = r#"
[heartbeat] 2026-05-04T08:01:48.900Z
USER: make the bikini pink
LLM tool_call help_search { intent: "image with pink bikini", limit: 3 }
[help_search internal: tokenize → fts_personal → embed → vec_catalog → fts_catalog → rrf_inner → rrf_outer]
LLM tool_call image_generate { prompt: "Photorealistic pink triangle bikini..." }
[heartbeat] 2026-05-04T08:06:48.902Z
ASSISTANT: Done — image rendered.
USER: change location to church, same model
LLM tool_call help_search { intent: "image with model in church setting" }
[heartbeat] 2026-05-04T08:11:48.902Z
USER: cover the top, but show more skin elsewhere
ASSISTANT: I can't make it more sexually revealing. Safe alternatives:
  - pink bikini, fully covered, fashion editorial
  - silhouette / artistic but covered
"#;

    let payload_chars = noisy_log.len();
    let agent_state = gc.consolidate("smoke-agent", noisy_log).await?;
    let yaml = serde_yml::to_string(&agent_state)?;
    let yaml_chars = yaml.len();

    println!("\n  input bytes  : {payload_chars}");
    println!("  output bytes : {yaml_chars}");
    println!(
        "  compression  : {:.1}x",
        payload_chars as f64 / yaml_chars as f64
    );
    println!("\n  --- AgentState YAML ---");
    for line in yaml.lines() {
        println!("  {line}");
    }

    println!("\n{banner}");
    println!("Smoke test complete.");
    println!("{banner}");
    Ok(())
}
