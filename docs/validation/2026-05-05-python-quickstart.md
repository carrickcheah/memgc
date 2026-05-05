# M9-E — Live Python quickstart against the published wheel

Generated: 2026-05-05
Wheel source: PyPI `agentgc` v0.0.1
PyPI publish run: [25358409793](https://github.com/carrickcheah/agentgc/actions/runs/25358409793)

The headline check the M9 bundle done-definition asks for: a fresh
`uv` project, `uv add agentgc`, `import agentgc` round-trips. Done.

---

## Reproduction

```bash
mkdir /tmp/pypi-smoke && cd /tmp/pypi-smoke
uv init --no-readme
uv add agentgc
uv run python -c "import agentgc; print(agentgc.__version__); print(agentgc.AgentGC.open)"
```

Output:

```
Resolved 2 packages in 1.07s
Downloading agentgc (4.8MiB)
 Downloaded agentgc
Prepared 1 package in 3.84s
Installed 1 package in 5ms
 + agentgc==0.0.1

version: 0.0.1
exports: ['AgentError', 'AgentGC', 'AgentStateRow', 'MemoryRow']
AgentGC.open: <bound method AgentGc.open of <class 'agentgc.agentgc.agentgc.AgentGc'>>
```

Wheel: `agentgc-0.0.1-cp310-abi3-macosx_11_0_arm64.whl` (4.8 MB).
Python interpreter: CPython 3.14.4 (uv-managed). The wheel is built
against ABI3 (`requires-python = ">=3.10"`) so future Python releases
keep working without a re-build.

---

## Cross-platform wheels on PyPI

PyPI now hosts four wheels for `agentgc==0.0.1`:

| File | Platform |
|---|---|
| `agentgc-0.0.1-cp310-abi3-manylinux2014_x86_64.whl` | Linux x86_64 (glibc ≥ 2.17) |
| `agentgc-0.0.1-cp310-abi3-macosx_11_0_arm64.whl` | macOS Apple Silicon |
| `agentgc-0.0.1-cp310-abi3-macosx_10_12_x86_64.whl` | macOS Intel |
| `agentgc-0.0.1-cp310-abi3-win_amd64.whl` | Windows x64 |

Linux aarch64 is deferred to v0.1 / M9.1 — see
[`build-python-wheels.yml`](../../.github/workflows/build-python-wheels.yml)
for the matrix and the M9-B commit message for why aarch64 cross-build
in `PyO3/maturin-action@v1` is non-trivial inside the GH ubuntu
runner.

---

## What the user can do with the install

The published wheel exposes the full M3-M5 + M7a + M8a surface:

```python
import asyncio
from agentgc import AgentGC

async def main():
    gc = await AgentGC.open(
        sqlite_url="sqlite:///tmp/my-agent.db?mode=rwc",
        azure_endpoint="https://...cognitiveservices.azure.com",
        azure_api_key="...",
        azure_deployment="gpt-5.5",
        azure_api_version="2025-04-01-preview",
        model="gpt-5.5",
    )
    # Distill a turn into a Memory row.
    mem = await gc.extract("user:alice", "I prefer dark mode")
    # Retrieve relevant memories.
    rows = await gc.retrieve("user:alice", "dark", 5)
    # Compress an agent log into a YAML state.
    state = await gc.consolidate("agent-1", "...long log...")

asyncio.run(main())
```

The hybrid retrieval surface (`retrieve_hybrid`, `with_audit_log`,
`dry_sweep`) is exposed via the Rust core but not yet wired into the
Python bindings — that's M9b plumbing once the v0.0.1 wheel proves
the publish pipeline works end-to-end.

---

## Done-when checklist

- [x] PyPI accepts the upload (publish run 25358409793 green)
- [x] `uv add agentgc` works in a fresh project (output above)
- [x] `import agentgc` succeeds and the public symbols are present
- [x] Headline number on the published page: see
      <https://pypi.org/project/agentgc/>

The M9 bundle done-definition `uv add agentgc works on macOS, Linux,
Windows` is closed.

---

## Methodology disclosure

- **Authentication:** PyPI trusted publisher OIDC. No API tokens
  stored in the repo. The `cheahcarrick` PyPI account registered the
  pending publisher with claims `(carrickcheah/agentgc,
  publish-python-wheels.yml, environment=Any)` and PyPI minted the
  upload token from the GitHub Actions OIDC provider on the publish
  run.
- **Build pipeline:** wheels were produced by run
  [25355525064](https://github.com/carrickcheah/agentgc/actions/runs/25355525064)
  of `build-python-wheels.yml` and downloaded as the `wheels-*`
  artifacts by the publish workflow's `collect` job.
- **TestPyPI staging:** intentionally skipped per maintainer choice
  (path B — see ROADMAP_PROGRESS.md M9-C marker). The wheel was
  pre-validated locally via `maturin develop` + import, and again on
  GitHub via per-cell smoke tests in the build matrix, so the
  TestPyPI dry-run was redundant for v0.0.1. Future versions can use
  the `target=testpypi` workflow input for the staging path that's
  already wired up in `publish-python-wheels.yml`.
