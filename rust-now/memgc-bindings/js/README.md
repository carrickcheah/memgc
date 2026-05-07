# memgc (npm)

> **Self-hostable AI memory for production agents** — calibrated decay,
> audit-trail-by-default, injection-safe. Apache 2.0.
>
> 📖 **Docs:** [memgc.dev](https://memgc.dev)
> 📦 **Repo:** [github.com/carrickcheah/memgc](https://github.com/carrickcheah/memgc)
> 🐍 **Python (live):** [pypi.org/project/memgc](https://pypi.org/project/memgc/)

## ⚠️ This is a placeholder

This npm package reserves the `memgc` name. **The native TypeScript
bindings are not shipped yet** — they land in M9b via `uniffi-rs`.
Importing this module throws an error to make sure you don't
silently end up with a broken integration.

## What's working today

- **Rust core** (the engine): `cargo add memgc --git https://github.com/carrickcheah/memgc`
- **Python wheel:** `uv add memgc` (macOS, Linux x86_64, Windows — works as of v0.0.2)
- **Local web inspector:** `cargo run -p memgc-ui -- --storage sqlite:///tmp/your.db`

## What MemGC does

Your agents remember things. Over time they remember too much, get
confused, and cost a fortune. MemGC throws away the old stuff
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

LongMemEval benchmark — **pending re-run**. A previously published R@5 = 0.984
was retracted on 2026-05-07 after the validation doc was found unreproducible
against the current `RetrieveConfig` and an independent re-measurement
returned R@5 ≈ 0.20. See the [retraction notice](https://github.com/carrickcheah/memgc/blob/main/docs/validation/2026-05-05-longmemeval-held-out.md);
a corrected number will land after a re-run against the current RRF-based pipeline.

## When TypeScript bindings ship

This package will gain a real implementation. Watch the GitHub
repo for the M9b milestone, or run `npm view memgc version` to see
when the version bumps past `0.0.x`.

## License

Apache 2.0 across the workspace. See
[LICENSE](https://github.com/carrickcheah/memgc/blob/main/LICENSE).
