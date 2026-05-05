# M9.1-W-E — Windows quickstart validation

Generated: 2026-05-06
Wheel: PyPI `agentgc==0.0.2` — `agentgc-0.0.2-py3-none-win_amd64.whl` (4.8 MB)
npm package: `agentgc@0.1.0` umbrella (Linux x64 + Windows x64 binaries bundled)

The M9.1-W bundle done-definition asks for two things on Windows: `uv add agentgc`
imports cleanly, and `bun add agentgc` loads the native binary. Both verified
on the Azure VM `agentgc-win-vm` (Windows Server 2022).

---

## Environment

| | |
|---|---|
| **Host** | Azure VM `agentgc-win-vm` (4.193.225.143) |
| **OS** | Windows Server 2022 Datacenter (10.0.20348-SP0, AMD64) |
| **Resource group** | `RG-AI-CONTACT-VM` (southeast-asia) |
| **Access path** | `az vm run-command invoke` (no inbound; NSG locked down) |
| **Python** | 3.12.10 (system-wide at `C:\Python312\`) |
| **uv** | 0.11.10 (installed via `python -m pip install uv`) |
| **Bun** | 1.3.13 |
| **Node** | v24.0.0 |

`az vm run-command` runs scripts as `NT AUTHORITY\SYSTEM`, whose default PATH
does not inherit the Machine PATH. Every script in this validation prepends
the Machine PATH explicitly:

```powershell
$env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + $env:Path
```

---

## `uv add agentgc` — Python wheel

### Steps

```powershell
$work = "C:\agentgc-validation\uv-$(Get-Random)"
New-Item -ItemType Directory -Path $work -Force | Out-Null
Set-Location $work
uv init --no-readme --quiet --python 3.12
uv add agentgc
uv run python -c "import agentgc; print('version:', agentgc.__version__); print('class:', agentgc.AgentGC)"
```

### Output

```
=== uv version ===
uv 0.11.10 (add376fd9 2026-05-05 x86_64-pc-windows-msvc)

=== uv add agentgc ===
[resolves and installs agentgc==0.0.2]

=== uv pip list (filtered) ===
agentgc 0.0.2

=== import + version ===
agentgc version: 0.0.2
AgentGC class: <class 'agentgc.agentgc.agentgc.AgentGc'>

=== platform info ===
python: 3.12.10
platform: Windows-2022Server-10.0.20348-SP0
machine: AMD64
exe: C:\agentgc-validation\uv-416488943\.venv\Scripts\python.exe

=== installed wheel info ===
version: 0.0.2
summary: Stateless memory-compression layer for autonomous AI agents
module file: C:\agentgc-validation\uv-416488943\.venv\Lib\site-packages\agentgc\__init__.py

=== ALL OK ===
```

The wheel resolved was `agentgc-0.0.2-py3-none-win_amd64.whl`. PyO3-generated
extension module loads, `AgentGC` class symbol resolves to the
`agentgc.agentgc.agentgc.AgentGc` Python class produced by uniffi.

---

## `bun add agentgc` — npm package

### Steps

```powershell
$work = "C:\agentgc-validation\bun-$(Get-Random)"
New-Item -ItemType Directory -Path $work -Force | Out-Null
Set-Location $work
bun init -y
bun add agentgc
```

### Install output

```
bun add v1.3.13 (bf2e2cec)
installed agentgc@0.1.0
1 package installed [1181.00ms]
```

### Package contents

```
node_modules\agentgc\
  agentgc.linux-x64-gnu.node    9.5 MB
  agentgc.win32-x64-msvc.node   9.9 MB
  index.d.ts                    2.7 KB
  index.js                      9.1 KB    (napi-rs auto-generated loader)
  package.json                  1.7 KB
  README.md                     2.1 KB
```

The umbrella package ships both the Linux and Windows binaries; the loader
in `index.js` picks the right `.node` based on `process.platform` and
`process.arch`. On this Windows host it picks `agentgc.win32-x64-msvc.node`.

### Smoke test (bun + node)

```typescript
import { AgentGC, AgentGCErrorCode } from "agentgc";

console.log("AgentGC:", typeof AgentGC, AgentGC.name);
console.log("AgentGC.open:", typeof AgentGC.open);
console.log("AgentGCErrorCode:", JSON.stringify(AgentGCErrorCode));
console.log("static methods:", Object.getOwnPropertyNames(AgentGC));
console.log("instance methods:", Object.getOwnPropertyNames(AgentGC.prototype));
console.log("=== Windows binary loaded successfully ===");
```

### Output (bun)

```
AgentGC: function AgentGC
AgentGC.open: function
AgentGCErrorCode: {"Init":"Init","Governor":"Governor","Extract":"Extract","Retrieve":"Retrieve","Consolidate":"Consolidate","Storage":"Storage"}
static methods: [ "length", "name", "open", "prototype" ]
instance methods: [ "consolidate", "extract", "retrieve", "constructor" ]
=== Windows binary loaded successfully ===
```

### Output (node v24.0.0, same script)

```
AgentGC: function AgentGC
AgentGC.open: function
AgentGCErrorCode: {"Init":"Init","Governor":"Governor","Extract":"Extract","Retrieve":"Retrieve","Consolidate":"Consolidate","Storage":"Storage"}
static methods: [ 'length', 'name', 'arguments', 'caller', 'prototype', 'open' ]
instance methods: [ 'consolidate', 'extract', 'retrieve', 'constructor' ]
=== Windows binary loaded successfully ===
```

Same surface in both runtimes: `AgentGC.open` (static async factory) plus
the three instance methods `consolidate`, `extract`, `retrieve`. The
`win32-x64-msvc.node` binding loads via `dlopen` equivalent without
missing-DLL errors, so the M9b auto-generated loader is wired correctly
for Windows.

---

## Outcome

| | |
|---|---|
| `uv add agentgc` resolves the win_amd64 wheel | ✅ |
| `import agentgc` succeeds, `AgentGC` class exposed | ✅ |
| `bun add agentgc` resolves the umbrella package | ✅ |
| `agentgc.win32-x64-msvc.node` loads in bun and node | ✅ |
| Public surface (`open`, `consolidate`, `extract`, `retrieve`) intact | ✅ |

Closes M9.1-W. Windows users can now use either install path
(`uv add agentgc` for Python or `bun add agentgc` for TypeScript) and get
a working binary on first try.

---

## What this does NOT cover

- macOS arm64 + x86_64 — no Mac runner; deferred to M9.2.
- Linux aarch64, Linux musl — deferred to M9.2.
- A real `AgentGC.open(...)` round-trip — needs Azure OpenAI credentials,
  which weren't passed to the VM. The smoke test above proves the binary
  loads and the symbol table is intact, which is what M9.1-W-E asks for.
