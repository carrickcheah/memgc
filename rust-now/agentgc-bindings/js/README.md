# agentgc (npm)

> **Self-hostable AI memory for production agents** — calibrated decay,
> audit-trail-by-default, injection-safe. Apache 2.0.
>
> 📖 **Docs:** [goagentgc.com](https://goagentgc.com)
> 📦 **Repo:** [github.com/carrickcheah/agentgc](https://github.com/carrickcheah/agentgc)
> 🐍 **Python (live):** [pypi.org/project/agentgc](https://pypi.org/project/agentgc/)

## ⚠️ This is a placeholder

This npm package reserves the `agentgc` name. **The native TypeScript
bindings are not shipped yet** — they land in M9b via `uniffi-rs`.
Importing this module throws an error to make sure you don't
silently end up with a broken integration.

## What's working today

- **Rust core** (the engine): `cargo add agentgc-core --git https://github.com/carrickcheah/agentgc`
- **Python wheel:** `uv add agentgc` (macOS, Linux x86_64, Windows — works as of v0.0.2)
- **Local web inspector:** `cargo run -p agentgc-ui -- --storage sqlite:///tmp/your.db`

## What AgentGC does

Your agents remember things. Over time they remember too much, get
confused, and cost a fortune. AgentGC throws away the old stuff
intelligently — so your agents stay sharp, fast, and cheap. Runs on
your own server.

The differentiation lives in five capabilities none of Mem0 / MemPalace
/ Letta / MemOS ship together:

1. **Calibrated decay** — 6-component weighted score + half-life. Math
   decides what stays, not an LLM judge.
2. **Audit-trail-by-default** — every memory carries a version chain;
   `history(lineage_id)` answers "what did the agent know on Tuesday?"
3. **Hybrid recall** — vector cosine + BM25 lexical, ID-merged via
   `tokio::join!`.
4. **Injection-safe** — six prompt-injection defenses borrowed from the
   openclaw paper.
5. **One Rust binary** — single self-contained executable, your data
   never leaves your network.

Validated on **LongMemEval R@5 = 0.984** on the 450-question held-out
split. See the [validation doc](https://github.com/carrickcheah/agentgc/blob/main/docs/validation/2026-05-05-longmemeval-held-out.md).

## When TypeScript bindings ship

This package will gain a real implementation. Watch the GitHub
repo for the M9b milestone, or run `npm view agentgc version` to see
when the version bumps past `0.0.x`.

## License

Apache 2.0 across the workspace. See
[LICENSE](https://github.com/carrickcheah/agentgc/blob/main/LICENSE).
