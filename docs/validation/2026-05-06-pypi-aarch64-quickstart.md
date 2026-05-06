# M9.2 (Linux aarch64, Python) — quickstart validation

Generated: 2026-05-06
PyPI release: `agentgc==0.0.4` ([live](https://pypi.org/project/agentgc/0.0.4/) since 2026-05-06T07:31Z)

The M9.2 Linux aarch64 sub-phase asks for one thing on the Python side:
prove `pip install agentgc==0.0.4` resolves the `manylinux2014_aarch64`
wheel and the package imports cleanly on arm64. Done — verified inside
an arm64 `python:3.12-slim` container under QEMU emulation.

---

## Coverage

`agentgc==0.0.4` ships **four** wheels:

| Wheel | Size | Platform |
|---|---|---|
| `agentgc-0.0.4-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.whl` | 4.5 MB | Linux x86_64 (glibc) |
| `agentgc-0.0.4-py3-none-manylinux_2_17_aarch64.manylinux2014_aarch64.whl` | 4.3 MB | **Linux aarch64 (glibc) — new** |
| `agentgc-0.0.4-py3-none-musllinux_1_2_x86_64.whl` | 4.9 MB | Linux x86_64 (Alpine/musl) |
| `agentgc-0.0.4-py3-none-win_amd64.whl` | 4.3 MB | Windows x64 |

macOS still deferred (no Mac runner). aarch64-musl deferred (no
production demand observed yet).

---

## Build path

The aarch64 wheel is cross-compiled from the existing x64 self-hosted
runner via `maturin-action` with `target: aarch64` + `manylinux: '2014'`,
which uses `ghcr.io/rust-cross/manylinux2014-cross:aarch64` Docker
image internally. Two iterations to reach green:

| Run | Symptom | Root cause |
|---|---|---|
| [25420647174](https://github.com/carrickcheah/agentgc/actions/runs/25420647174) | `ring/include/ring-core/asm_base.h:73 #error "ARM assembler must define __ARM_ARCH"` | Cross GCC didn't define `__ARM_ARCH` for the target. |
| [25421005996](https://github.com/carrickcheah/agentgc/actions/runs/25421005996) | Same error after adding `-march=armv8-a` | GCC's C frontend defines `__ARM_ARCH` with `-march=armv8-a`, but the asm-via-cpp frontend doesn't always. |
| [25421126914](https://github.com/carrickcheah/agentgc/actions/runs/25421126914) | All four jobs green | Explicit `-D__ARM_ARCH=8` in `CFLAGS_aarch64_unknown_linux_gnu`. |

The fix lives in `before-script-linux:` of the maturin-action invocation:

```yaml
before-script-linux: |
  export CFLAGS_aarch64_unknown_linux_gnu="-march=armv8-a -D__ARM_ARCH=8"
  export CXXFLAGS_aarch64_unknown_linux_gnu="-march=armv8-a -D__ARM_ARCH=8"
```

The smoke test inside the build job runs the freshly-built aarch64
wheel under QEMU userspace emulation (binfmt registered on the runner
via `tonistiigi/binfmt --install arm64`).

---

## Reproduction (post-publish)

```sh
docker run --rm --platform linux/arm64 python:3.12-slim sh -c '
  uname -m                       # → aarch64
  python3 -m venv /tmp/v
  /tmp/v/bin/pip install agentgc==0.0.4
  /tmp/v/bin/python -c "
import agentgc
print(\"version:\", agentgc.__version__)
print(\"AgentGC class:\", agentgc.AgentGC)
print(\"AgentGC.open:\", agentgc.AgentGC.open)
"
'
```

Output:

```
aarch64
Successfully installed agentgc-0.0.4

Name: agentgc
Version: 0.0.4
Summary: Stateless memory-compression layer for autonomous AI agents
License: Apache-2.0

version: 0.0.4
AgentGC class: <class 'agentgc.agentgc.agentgc.AgentGc'>
AgentGC.open: <bound method AgentGc.open of <class 'agentgc.agentgc.agentgc.AgentGc'>>
```

pip's resolver picked the `manylinux2014_aarch64` wheel based on the
container's reported architecture (`uname -m == aarch64`), and the
binding loaded correctly under QEMU emulation. Native ARM hardware
(AWS Graviton, Apple Silicon Linux VMs, GCP Tau T2A, etc.) will hit
the same path with even better performance since they don't need
emulation.

---

## What this validates

| Check | Result |
|---|---|
| PyPI hosts an aarch64 wheel for v0.0.4 | ✅ |
| `pip install agentgc==0.0.4` on arm64 picks the manylinux_aarch64 wheel | ✅ |
| Wheel installs without warnings | ✅ |
| `import agentgc` succeeds (libagentgc.so loads under arm64 + glibc) | ✅ |
| `agentgc.__version__ == "0.0.4"` (matches package metadata) | ✅ |
| `AgentGC` class + `.open` factory available | ✅ |

Closes M9.2 (Python aarch64). The same approach will extend to
**npm aarch64** (separate sub-phase) — `agentgc.linux-arm64-gnu.node`
in the umbrella package.

---

## What this does NOT cover

- A real `AgentGC.open(...)` round-trip — needs Azure OpenAI credentials.
- aarch64-musl (Alpine on ARM) — separate combinatorial entry, deferred.
- macOS arm64 — still blocked on Mac runner.
- npm `linux-arm64-gnu.node` — not yet built; M9.2-npm is the next slice.
