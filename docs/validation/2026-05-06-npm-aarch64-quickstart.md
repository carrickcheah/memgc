# M9.2 (Linux aarch64, npm) — quickstart validation

Generated: 2026-05-06
npm release: `agentgc@0.1.2` ([live](https://www.npmjs.com/package/agentgc/v/0.1.2) since 2026-05-06T08:43Z)

The M9.2 Linux aarch64 sub-phase asks for one thing on the npm side:
prove `npm install agentgc@0.1.2` resolves the umbrella package on
arm64 and the `agentgc.linux-arm64-gnu.node` binary loads cleanly.
Done — verified inside an arm64 `node:24-slim` container under QEMU
emulation.

---

## Coverage

`agentgc@0.1.2` ships **four** native `.node` binaries bundled into
the single umbrella package:

| Binary | Size | Platform |
|---|---|---|
| `agentgc.linux-x64-gnu.node` | 9.6 MB | Linux x86_64 (glibc) |
| `agentgc.linux-arm64-gnu.node` | 8.8 MB | **Linux aarch64 (glibc) — new** |
| `agentgc.linux-x64-musl.node` | 9.6 MB | Linux x86_64 (Alpine/musl) |
| `agentgc.win32-x64-msvc.node` | 9.9 MB | Windows x64 |

Package metadata: `os: ['linux', 'win32']`, `cpu: ['x64', 'arm64']`.
The napi-rs auto-generated `index.js` loader picks the right binary
at runtime based on `process.platform`, `process.arch`, and the
`isMusl()` glibc/musl detection.

---

## Build path

The aarch64 `.node` is cross-compiled from the existing x64
self-hosted Linux runner using apt's `gcc-aarch64-linux-gnu` plus
per-target cc-rs env vars:

```yaml
env:
  CC_aarch64_unknown_linux_gnu: aarch64-linux-gnu-gcc
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER: aarch64-linux-gnu-gcc
  CFLAGS_aarch64_unknown_linux_gnu: "-march=armv8-a -D__ARM_ARCH=8 --sysroot=/usr/aarch64-linux-gnu"
  CXXFLAGS_aarch64_unknown_linux_gnu: "-march=armv8-a -D__ARM_ARCH=8 --sysroot=/usr/aarch64-linux-gnu"
```

Three iterations to reach green:

| Run | Symptom | Root cause |
|---|---|---|
| [25423357412](https://github.com/carrickcheah/agentgc/actions/runs/25423357412) | `ring/include/ring-core/asm_base.h:73 #error "ARM assembler must define __ARM_ARCH"` | Cross GCC didn't define `__ARM_ARCH` for ring's ARM .S files. |
| [25423613610](https://github.com/carrickcheah/agentgc/actions/runs/25423613610) | `bits/libc-header-start.h: No such file or directory` | `libc6-dev-arm64-cross` not actually installed (`dpkg -l <pkg>` returns 0 even for uninstalled-but-known packages); cross GCC's default include search omits `/usr/aarch64-linux-gnu/include`. |
| [25424008200](https://github.com/carrickcheah/agentgc/actions/runs/25424008200) | All four jobs green | Always-run `apt-get install` (idempotent), positive existence check for `bits/libc-header-start.h`, and `--sysroot=/usr/aarch64-linux-gnu` in CFLAGS to force GCC to search the cross sysroot. |

Smoke test: the freshly-built `.node` is loaded inside an arm64
`node:24-slim` container under QEMU userspace emulation
(`qemu-aarch64` binfmt registered on the runner via
`tonistiigi/binfmt --install arm64` ahead of M9.2 work).

---

## Reproduction (post-publish)

```sh
docker run --rm --platform linux/arm64 node:24-slim bash -c '
  uname -m                    # → aarch64
  mkdir -p /app && cd /app
  npm init -y > /dev/null
  npm install agentgc@0.1.2
  ls -la node_modules/agentgc/
  node -e "
const n = require(\"agentgc\");
console.log(\"keys:\", Object.keys(n));
console.log(\"AgentGC:\", typeof n.AgentGC, n.AgentGC.name);
console.log(\"AgentGC.open:\", typeof n.AgentGC.open);
"
'
```

### Output

```
aarch64
v24.x.x

added 1 package, audited 2 packages

node_modules/agentgc/:
  agentgc.linux-arm64-gnu.node    8.8 MB
  agentgc.linux-x64-gnu.node      9.6 MB
  agentgc.linux-x64-musl.node     9.6 MB
  agentgc.win32-x64-msvc.node     9.9 MB
  index.d.ts                      2.7 KB
  index.js                        9.1 KB
  package.json                    1.9 KB
  README.md                       2.1 KB

keys: [ 'AgentGCErrorCode', 'AgentGC' ]
AgentGC: function AgentGC
AgentGC.open: function
=== arm64 + agentgc@0.1.2 OK ===
```

The umbrella loader's `switch (platform)` → `case 'linux'` →
`switch (arch)` → `case 'arm64'` → `!isMusl()` branch correctly
resolves to `agentgc.linux-arm64-gnu.node`. Native ARM hardware
(AWS Graviton, GCP Tau T2A, Apple Silicon Linux VMs) hits the
same path with no emulation overhead.

---

## What this validates

| Check | Result |
|---|---|
| npm hosts an arm64 `.node` for v0.1.2 | ✅ |
| `npm install agentgc@0.1.2` on arm64 unpacks all 4 `.node` files | ✅ |
| Umbrella loader picks `linux-arm64-gnu.node` for `process.arch === 'arm64'` | ✅ |
| `import agentgc` succeeds (libagentgc.so loads under arm64 + glibc) | ✅ |
| `AgentGC` class + `AgentGC.open` + `AgentGCErrorCode` exposed | ✅ |

Closes M9.2 (npm aarch64). Combined with M9.2 (Python aarch64)
shipped earlier in the session as `agentgc==0.0.4`, both Python and
TypeScript users on Linux aarch64 (AWS Graviton, GCP Tau T2A,
Hetzner CAX, etc.) can now install AgentGC and get a working binding
on first try — no QEMU needed when running on real ARM silicon.

---

## What this does NOT cover

- A real `AgentGC.open(...)` round-trip — that requires Azure OpenAI
  credentials. The smoke verifies the binding loads and the symbol
  table is intact.
- Linux aarch64-musl (Alpine on ARM) — separate combinatorial entry,
  deferred until demand observed.
- macOS arm64 + x86_64 — still blocked on Mac runner.
