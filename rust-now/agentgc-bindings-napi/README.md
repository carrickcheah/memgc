# agentgc — Node.js / Bun bindings

`bun add agentgc` (or `npm install agentgc`).

Self-hostable AI memory for production agents. Calibrated decay,
audit-trail-by-default, injection-safe. Same engine as the Python
package (`uv add agentgc`).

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

Errors throw with a `[CODE]` prefix in the message: `[INIT]`, `[GOVERNOR]`,
`[EXTRACT]`, `[RETRIEVE]`, `[CONSOLIDATE]`, `[STORAGE]`. Same six codes the
Python `AgentGCError` exposes.

Full docs: <https://goagentgc.com> · Source: <https://github.com/carrickcheah/agentgc>
