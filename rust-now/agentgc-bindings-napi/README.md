# agentgc — Node.js / Bun bindings

`bun add agentgc` (or `npm install agentgc`).

Self-hostable AI memory for production agents. Calibrated decay,
audit-trail-by-default, injection-safe. Same engine as the Python
package (`uv add agentgc`) and the Rust crate (`cargo add agentgc`).

```typescript
import { AgentGC } from 'agentgc';

const gc = await AgentGC.open({
  sqliteUrl: 'sqlite://./agentgc.db',
  azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT!,
  azureApiKey: process.env.AZURE_OPENAI_API_KEY!,
  azureDeployment: 'gpt-4o-mini',
  azureApiVersion: '2024-08-01-preview',
  model: 'gpt-4o-mini',
});

const memory = await gc.extract('user-123', 'I prefer dark mode.');
const hits = await gc.retrieve('user-123', 'theme preference', 5);
const snapshot = await gc.consolidate('user-123', longChatLog);
```

## Platform support — v0.1.0

| Platform | Support | Notes |
|---|---|---|
| **Linux x64 (gnu)** | ✅ shipped | Tested on Ubuntu 22.04 + Debian 12 |
| **Windows x64 (msvc)** | ✅ shipped (new in 0.1.0) | Built on Windows Server 2022 + VS 2022 Build Tools |
| macOS arm64 (Apple Silicon) | ⏳ deferred to M9.2 | Use `uv add agentgc` (Python) for now |
| macOS x64 (Intel) | ⏳ deferred to M9.2 | Use `uv add agentgc` (Python) for now |
| Linux aarch64 | ⏳ deferred to M9.2 | Use `uv add agentgc` (Python) for now |
| Linux x64 musl (Alpine) | ⏳ deferred to M9.2 | Use `uv add agentgc` (Python) for now |

If you're on a deferred platform and need `bun add agentgc` immediately,
the [Python package](https://pypi.org/project/agentgc/) covers all
platforms today: `uv add agentgc`.

## Errors

Errors throw with a `[CODE]` prefix in the message: `[INIT]`, `[GOVERNOR]`,
`[EXTRACT]`, `[RETRIEVE]`, `[CONSOLIDATE]`, `[STORAGE]`. Same six codes the
Python `AgentGCError` exposes.

```typescript
try {
  const gc = await AgentGC.open(opts);
} catch (e) {
  if ((e as Error).message.startsWith('[INIT]')) {
    // Database open failed, migration error, bad URL, etc.
  }
}
```

Full docs: <https://goagentgc.com> · Source: <https://github.com/carrickcheah/agentgc>
