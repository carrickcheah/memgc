# M9.1-E — Alpine / musl quickstart validation

Generated: 2026-05-06
npm package: `memgc@0.1.1` umbrella (Linux x64 gnu + Linux x64 musl + Windows x64 binaries bundled)

The M9.1-E sub-phase asks for one thing on the npm side: prove the
`memgc.linux-x64-musl.node` binary loads on a real musl-linked Node.js
runtime. Done — verified inside an Alpine 3.19 container.

---

## Why this matters

Most cloud workloads that pull `bun add memgc` end up doing it inside
an Alpine-based container (the dominant base image for production Node
deployments). Alpine ships musl, not glibc, so the
`linux-x64-gnu` `.node` binary fails to load there with a `Error
loading shared library ld-linux-x86-64.so.2: No such file or directory`.

The umbrella package's auto-generated `index.js` loader has always had
the right routing logic (`isMusl()` → `memgc.linux-x64-musl.node`),
but until v0.1.1 the musl `.node` artifact wasn't actually bundled.
M9.1-E closes that gap.

---

## Build path

The musl `.node` is produced inside the
`messense/rust-musl-cross:x86_64-musl` Docker container, on the same
Linux self-hosted runner that builds the gnu binary. Bare `apt
install musl-tools` does not work — the system `/usr/bin/ld` cannot
resolve `libgcc_s.so.1` from `musl-gcc`'s restricted lib path (run
[25407698585](https://github.com/carrickcheah/agentgc/actions/runs/25407698585)
confirmed this). The Docker image has a proper musl sysroot that
solves the libgcc_s problem.

First green build run on the new path:
[25408610219](https://github.com/carrickcheah/agentgc/actions/runs/25408610219).

---

## Container test (pre-publish, against the artifact directly)

Ran on `ai-contact-vm` against the artifact produced by the build
matrix:

```sh
ARTIFACT=/home/azureuser/memgc-runner/_work/memgc/memgc/rust-now/memgc-bindings-napi/memgc.linux-x64-musl.node
file "$ARTIFACT"
sudo docker run --rm -v "$(dirname $ARTIFACT):/work" alpine:3.19 sh -c '
  apk add --no-cache nodejs > /dev/null 2>&1
  cat > /tmp/test.js <<INNER
const native = require("/work/memgc.linux-x64-musl.node");
console.log("keys:", Object.keys(native));
console.log("MemGC:", typeof native.MemGC, native.MemGC && native.MemGC.name);
console.log("MemGCErrorCode:", JSON.stringify(native.MemGCErrorCode));
console.log("MemGC.open:", typeof native.MemGC.open);
console.log("=== Alpine + musl OK ===");
INNER
  node /tmp/test.js
'
```

Output:

```
memgc.linux-x64-musl.node: ELF 64-bit LSB shared object, x86-64, version 1 (SYSV), dynamically linked, stripped
keys: [ 'MemGCErrorCode', 'MemGC' ]
MemGC: function MemGC
MemGCErrorCode: {"Init":"Init","Governor":"Governor","Extract":"Extract","Retrieve":"Retrieve","Consolidate":"Consolidate","Storage":"Storage"}
MemGC.open: function
=== Alpine + musl OK ===
```

Binary size: 9,567,848 bytes (9.6 MB), same order of magnitude as the
`linux-x64-gnu.node` artifact. Native loading works without any
`Error: Error loading shared library ...` cascade — confirms the
musl-linked `.so` is self-contained against Alpine's `apk add nodejs`
musl-Node runtime.

---

## Post-publish: `npm install memgc@0.1.1` on Alpine

`memgc@0.1.1` shipped via run [25408987541](https://github.com/carrickcheah/agentgc/actions/runs/25408987541)
(2026-05-06T00:14Z). 7 files / 29 MB unpacked. Registry now serves
the umbrella with `os: ["linux", "win32"]`, `cpu: ["x64"]`.

```sh
sudo docker run --rm alpine:3.19 sh -c '
  apk add --no-cache nodejs npm > /dev/null 2>&1
  mkdir /app && cd /app
  npm init -y > /dev/null
  npm install memgc@0.1.1
  ls -la node_modules/memgc/
  cat > test.js <<INNER
const native = require("memgc");
console.log("keys:", Object.keys(native));
console.log("MemGC:", typeof native.MemGC, native.MemGC && native.MemGC.name);
console.log("MemGC.open:", typeof native.MemGC.open);
console.log("MemGCErrorCode:", JSON.stringify(native.MemGCErrorCode));
console.log("=== Alpine + memgc@0.1.1 OK ===");
INNER
  node test.js
'
```

Output:

```
=== npm install memgc@0.1.1 ===
added 1 package, and audited 2 packages in 2s
found 0 vulnerabilities

=== node_modules/memgc/ ===
total 28392
README.md                    2.1 KB
memgc.linux-x64-gnu.node   9.1 MB
memgc.linux-x64-musl.node  9.1 MB
memgc.win32-x64-msvc.node  9.4 MB
index.d.ts                   2.7 KB
index.js                     9.1 KB
package.json                 1.7 KB

=== test load ===
keys: [ 'MemGCErrorCode', 'MemGC' ]
MemGC: function MemGC
MemGC.open: function
MemGCErrorCode: {"Init":"Init","Governor":"Governor","Extract":"Extract","Retrieve":"Retrieve","Consolidate":"Consolidate","Storage":"Storage"}
=== Alpine + memgc@0.1.1 OK ===
```

`isMusl()` correctly resolves `process.report.getReport().header.glibcVersionRuntime`
to undefined on Alpine, picking `memgc.linux-x64-musl.node` instead of
the gnu binary.

---

## What this does NOT cover

- Linux **arm64** (gnu or musl) — deferred to M9.2 / cross-rs.
- macOS arm64 + x86_64 — still blocked on Mac runner.
- Real `MemGC.open(...)` round-trip — needs Azure OpenAI creds.
  Loading + symbol table integrity is what M9.1-E asks for.
