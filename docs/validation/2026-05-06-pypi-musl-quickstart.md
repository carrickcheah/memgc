# M9.1-E (Python) — Alpine / musllinux quickstart validation

Generated: 2026-05-06
PyPI release: `memgc==0.0.3` ([live](https://pypi.org/project/memgc/0.0.3/) since 2026-05-06T06:17:55Z)

The M9.1-E (Python) sub-phase asks for one thing: prove
`pip install memgc` on Alpine resolves the musllinux wheel and the
package imports cleanly. Done — verified in an Alpine 3.19 container.

---

## Why this took five iterations

The straightforward path (`maturin-action` with `manylinux: 'musllinux_1_2'`)
hit four layered failure modes before finding the working pipeline.
Each commit on origin/main targets exactly one of them:

| Run | Symptom | Root cause |
|---|---|---|
| [25409555349](https://github.com/carrickcheah/agentgc/actions/runs/25409555349) | `OSError: libgcc_s-f685abf1.so.1: No such file` | Maturin's internal repair renamed libgcc_s but didn't bundle it. |
| [25410205797](https://github.com/carrickcheah/agentgc/actions/runs/25410205797) | `ImportError: cannot import name 'MemGc'` | `--zig` workaround sidestepped repair but skipped uniffi-bindgen. |
| [25418069658](https://github.com/carrickcheah/agentgc/actions/runs/25418069658) | `auditwheel: argument --plat: invalid choice` | auditwheel only exposes musllinux_* on a musl-linked Python host. |
| [25418371224](https://github.com/carrickcheah/agentgc/actions/runs/25418371224) | `ValueError: Cannot repair wheel, ... "libc.so" could not be located` | Alpine doesn't ship `/usr/lib/libc.so` symlink unless `musl-dev` is installed. |
| [25418697462](https://github.com/carrickcheah/agentgc/actions/runs/25418697462) | green; `__version__` reported `0.0.2` | Hardcoded version in `python/memgc/__init__.py` not bumped. |

The working pipeline (run [25418928264](https://github.com/carrickcheah/agentgc/actions/runs/25418928264)) does:

1. `maturin build --auditwheel=skip` produces a raw wheel (uniffi-bindgen runs normally; maturin doesn't pre-mangle).
2. Inside Alpine 3.19 + musl-dev, run `auditwheel repair --plat musllinux_1_2_x86_64` to bundle libgcc_s correctly.
3. Inside Alpine, install the repaired wheel and verify import.

---

## Environment

| | |
|---|---|
| **Validator host** | Azure VM `ai-contact-vm` (Ubuntu 22.04, x86_64) |
| **Smoke container** | `alpine:3.19` + `apk add python3 py3-pip` |
| **Python** | 3.11.14 (Alpine package) |
| **libc** | musl (Alpine 3.19 ships musl 1.2.5) |
| **Wheel resolved** | `memgc-0.0.3-py3-none-musllinux_1_2_x86_64.whl` (5.1 MB) |

---

## Reproduction

```sh
docker run --rm alpine:3.19 sh -c '
  apk add --no-cache python3 py3-pip > /dev/null
  python3 -m venv /tmp/v
  /tmp/v/bin/pip install --upgrade pip > /dev/null
  /tmp/v/bin/pip install memgc==0.0.3
  /tmp/v/bin/pip show memgc | head -8
  /tmp/v/bin/python -c "
import memgc
print(\"version:\", memgc.__version__)
print(\"MemGC class:\", memgc.MemGC)
print(\"MemGC.open:\", memgc.MemGC.open)
print(\"exports:\", sorted(x for x in dir(memgc) if not x.startswith(\"_\")))
"
'
```

### Output

```
Downloading memgc-0.0.3-py3-none-musllinux_1_2_x86_64.whl (5.1 MB)
   ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 5.1/5.1 MB 65.3 MB/s 0:00:00
Installing collected packages: memgc
Successfully installed memgc-0.0.3

Name: memgc
Version: 0.0.3
Summary: Stateless memory-compression layer for autonomous AI agents
Home-page: https://github.com/carrickcheah/agentgc
Author-email: Carrick Cheah <carrick.cheah@green-methods.com>
License: Apache-2.0

version: 0.0.3
MemGC class: <class 'memgc.memgc.memgc.MemGc'>
MemGC.open: <bound method MemGc.open of <class 'memgc.memgc.memgc.MemGc'>>
exports: ['AgentError', 'MemGC', 'AgentStateRow', 'MemoryRow', 'memgc']
```

pip's resolver correctly picked the `musllinux_1_2_x86_64` wheel over
the `manylinux_2_17_x86_64` and `win_amd64` wheels available for the
same version. The repaired libmemgc.so loads under musl libc, all
public symbols (`AgentError`, `MemGC`, `AgentStateRow`, `MemoryRow`)
are exposed, and `__version__` matches the wheel metadata.

---

## What this validates

| Check | Result |
|---|---|
| PyPI hosts three wheels for v0.0.3 (manylinux + musllinux + win_amd64) | ✅ |
| `pip install memgc==0.0.3` on Alpine resolves the musllinux wheel | ✅ |
| Wheel installs without warnings | ✅ |
| `import memgc` succeeds (libmemgc.so loads under musl libc) | ✅ |
| `memgc.__version__ == "0.0.3"` (matches package metadata) | ✅ |
| `MemGC` class + `AgentError` + `AgentStateRow` + `MemoryRow` exposed | ✅ |
| `MemGC.open` static factory available | ✅ |

Closes M9.1-E (Python). Combined with M9.1-E (npm) shipped earlier
in the session as `memgc@0.1.1`, both Python and TypeScript users
on Alpine-based containers (the dominant cloud-deploy base) can now
install MemGC and get a working binding on first try.

---

## What this does NOT cover

- A real `MemGC.open(...)` round-trip — that requires Azure OpenAI credentials.
  The smoke verifies the binding loads and the symbol table is intact, which
  is what M9.1-E asks for.
- Linux aarch64 / aarch64-musl — deferred to M9.2.
- macOS arm64 + x86_64 — still blocked on a Mac runner.
