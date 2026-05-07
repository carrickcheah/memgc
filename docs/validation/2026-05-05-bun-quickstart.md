# Bun quickstart validation — 2026-05-05

`bun add memgc@0.0.2` from a fresh project. Verifies M9b-F's bundle done-definition.

## Environment

- **Host:** Azure VM `ai-contact-vm` (Ubuntu 22.04, x86_64)
- **Bun:** 1.3.13
- **Node:** v20.20.2 (host has 20; the published binary works on Node ≥18)
- **Runner:** `memgc-azure-runner` self-hosted on the same VM
- **Reason for VM-side validation:** v0.0.2 ships only the `linux-x64-gnu` binary. macOS/Windows are deferred to M9.1. The Azure VM is the only Linux host immediately available for fresh-install testing.

## Steps

```sh
# Fresh /tmp directory, no prior memgc install
rm -rf /tmp/memgc-bun-quickstart
mkdir -p /tmp/memgc-bun-quickstart
cd /tmp/memgc-bun-quickstart
bun init -y
bun add memgc
```

`bun add` resolved one package and installed in 790ms:

```
Saved lockfile
installed memgc@0.0.2
1 package installed [790.00ms]
```

`node_modules/memgc/` contents:

```
README.md                    2.1 KB
memgc.linux-x64-gnu.node   9.6 MB    (the actual native binary)
index.d.ts                   2.7 KB    (TypeScript declarations)
index.js                     9.1 KB    (napi-rs auto-generated loader)
package.json                 1.6 KB
```

## Smoke test

```typescript
// smoke.ts
import { MemGC, MemGCErrorCode } from 'memgc';

console.log('memgc loaded ok; codes:', Object.keys({ ...MemGCErrorCode }));

// Force an INIT failure with an obviously bad SQLite path.
let initErr: Error | null = null;
try {
  await MemGC.open({
    sqliteUrl: 'sqlite:///nonexistent-dir-fail/db',
    azureEndpoint: 'https://example.invalid',
    azureApiKey: 'sk-fake',
    azureDeployment: 'fake',
    azureApiVersion: '2024-08-01-preview',
    model: 'gpt-4o-mini',
  });
} catch (e) {
  initErr = e as Error;
}
console.log('INIT-error path:', initErr?.message?.slice(0, 80));

// Open against in-memory SQLite — no real db needed.
const gc = await MemGC.open({
  sqliteUrl: 'sqlite::memory:',
  azureEndpoint: 'https://example.invalid',
  azureApiKey: 'sk-fake',
  azureDeployment: 'fake',
  azureApiVersion: '2024-08-01-preview',
  model: 'gpt-4o-mini',
});
console.log('opened in-memory gc ok');

// Force an EXTRACT failure (Azure endpoint is bogus).
let extractErr: Error | null = null;
try {
  await gc.extract('user-123', 'I prefer dark mode.');
} catch (e) {
  extractErr = e as Error;
}
console.log('EXTRACT-error path:', extractErr?.message?.slice(0, 80));

console.log('M9b-F SMOKE OK');
```

## Output

```
memgc loaded ok; codes: [ "Init", "Governor", "Extract", "Retrieve", "Consolidate", "Storage" ]
INIT-error path: [INIT] sqlite open: storage backend error: error returned from database: (code:
opened in-memory gc ok
EXTRACT-error path: [EXTRACT] extract: LLM error: LLM transport error: error sending request for url
M9b-F SMOKE OK
```

## What this verifies

- `bun add memgc@0.0.2` installs cleanly from npm (no token, no auth)
- The native `.node` binary loads via the napi-rs auto-generated loader
- All six `MemGCError` codes are exported and reachable from JS:
  `Init`, `Governor`, `Extract`, `Retrieve`, `Consolidate`, `Storage`
- The error envelope matches the documented `[CODE]` prefix pattern,
  identical to what the Python `memgc` package exposes
- `MemGC.open()` with an in-memory SQLite URL succeeds — proves
  the storage init path
- `gc.extract()` correctly surfaces an `[EXTRACT]` error when the
  underlying LLM call fails (bad Azure endpoint), proving the
  error mapping from `memgc::AgentError::Extract` →
  napi `Error` with prefixed message

## Conclusion

**M9b-F gate: ✅ green.** `bun add memgc` works on Linux x64 (Ubuntu
22.04) with bun 1.3.13. macOS / Windows / Linux-aarch64 / Linux-musl
are deferred to M9.1.
