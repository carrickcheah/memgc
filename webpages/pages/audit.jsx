// Audit & lineage page
function Audit() {
  const shell = useShell();
  const tocItems = [
    { id: 'tldr', label: 'TL;DR' },
    { id: 'lineage', label: 'Per-row lineage' },
    { id: 'columns', label: 'The three columns', level: 3 },
    { id: 'updates', label: 'How updates work', level: 3 },
    { id: 'history', label: 'Reading the chain', level: 3 },
    { id: 'roadmap', label: 'Operations log (roadmap)' },
    { id: 'compliance', label: 'Compliance posture' },
  ];

  const memoryStatusCode = {
    code: `<span style="color:#7A6E63"># Every Memory row carries a status / version / lineage_id triple.</span>
<span style="color:oklch(0.50 0.14 250)">from</span> typing <span style="color:oklch(0.50 0.14 250)">import</span> Literal

Status = Literal[<span style="color:oklch(0.55 0.14 30)">"active"</span>, <span style="color:oklch(0.55 0.14 30)">"archived"</span>]

<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>Memory</strong></span>(BaseModel):
    id:         <span style="color:#1B1714">str</span>
    text:       <span style="color:#1B1714">str</span>
    <span style="color:#7A6E63"># ... other fields ...</span>
    status:     Status = <span style="color:oklch(0.55 0.14 30)">"active"</span>     <span style="color:#7A6E63"># 'archived' rows are kept, not destroyed</span>
    version:    <span style="color:#1B1714">int</span> = <span style="color:#7A6E63">1</span>                  <span style="color:#7A6E63"># monotonic per lineage; starts at 1</span>
    lineage_id: <span style="color:#1B1714">str</span> = <span style="color:oklch(0.55 0.14 30)">""</span>                 <span style="color:#7A6E63"># shared id across every version</span>`,
    raw: `# Every Memory row carries a status / version / lineage_id triple.
from typing import Literal

Status = Literal["active", "archived"]

class Memory(BaseModel):
    id:         str
    text:       str
    # ... other fields ...
    status:     Status = "active"     # 'archived' rows are kept, not destroyed
    version:    int = 1               # monotonic per lineage; starts at 1
    lineage_id: str = ""              # shared id across every version`,
  };

  const updateFlowCode = {
    code: `<span style="color:#7A6E63"># v1: brand-new memory. status='active', version=1, lineage_id=id.</span>
m1 = mc.storage.save(Memory(text=<span style="color:oklch(0.55 0.14 30)">"User prefers dark mode"</span>))

<span style="color:#7A6E63"># Later, the user changes their mind. extract() detects a semantic overlap</span>
<span style="color:#7A6E63"># and supersedes m1 with a new row carrying the SAME lineage_id, version+1.</span>
m2 = mc.storage.save(Memory(
    text=<span style="color:oklch(0.55 0.14 30)">"User prefers light mode in the morning, dark at night"</span>,
    lineage_id=m1.lineage_id,
    version=m1.version + <span style="color:#7A6E63">1</span>,
))
<span style="color:#7A6E63"># m1.status auto-flips to 'archived' at the same time.</span>

<span style="color:#7A6E63"># Result: lineage has 2 rows. version 1 (archived) + version 2 (active).</span>
<span style="color:#7A6E63"># Nothing is destroyed; the old value is recoverable.</span>`,
    raw: `# v1: brand-new memory. status='active', version=1, lineage_id=id.
m1 = mc.storage.save(Memory(text="User prefers dark mode"))

# Later, the user changes their mind. extract() detects a semantic overlap
# and supersedes m1 with a new row carrying the SAME lineage_id, version+1.
m2 = mc.storage.save(Memory(
    text="User prefers light mode in the morning, dark at night",
    lineage_id=m1.lineage_id,
    version=m1.version + 1,
))
# m1.status auto-flips to 'archived' at the same time.

# Result: lineage has 2 rows. version 1 (archived) + version 2 (active).
# Nothing is destroyed; the old value is recoverable.`,
  };

  const historyCode = {
    code: `<span style="color:#7A6E63"># Read the full chain (active + archived) for one lineage:</span>
chain = mc.storage.history(lineage_id=m1.lineage_id)

<span style="color:oklch(0.50 0.14 250)">for</span> m <span style="color:oklch(0.50 0.14 250)">in</span> chain:
    <span style="color:oklch(0.50 0.14 250)">print</span>(<span style="color:oklch(0.55 0.14 30)">f"v</span><span style="color:oklch(0.55 0.14 30)">{m.version}</span><span style="color:oklch(0.55 0.14 30)"> [</span><span style="color:oklch(0.55 0.14 30)">{m.status}</span><span style="color:oklch(0.55 0.14 30)">] </span><span style="color:oklch(0.55 0.14 30)">{m.created_at}</span><span style="color:oklch(0.55 0.14 30)"> — </span><span style="color:oklch(0.55 0.14 30)">{m.text}</span><span style="color:oklch(0.55 0.14 30)">"</span>)
<span style="color:#7A6E63"># v1 [archived] 2026-04-12T09:14:02Z — User prefers dark mode
# v2 [active]   2026-05-01T17:22:48Z — User prefers light mode in the morning, dark at night</span>`,
    raw: `# Read the full chain (active + archived) for one lineage:
chain = mc.storage.history(lineage_id=m1.lineage_id)

for m in chain:
    print(f"v{m.version} [{m.status}] {m.created_at} — {m.text}")
# v1 [archived] 2026-04-12T09:14:02Z — User prefers dark mode
# v2 [active]   2026-05-01T17:22:48Z — User prefers light mode in the morning, dark at night`,
  };

  return (
    <div className="app">
      <Topbar section="docs" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="audit" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Concepts</span>
            <span className="sep">/</span>
            <span>Audit & lineage</span>
          </div>

          <div className="eyebrow">Concepts · v0.3</div>
          <h1 className="h1">Audit & <em>lineage.</em></h1>
          <p className="lede">
            Every memory carries a built-in version chain. Updates archive the prior row rather
            than overwrite it, so MemGC can always answer the compliance review's hardest
            question: <em style={{color:'var(--ink-3)', fontStyle:'italic'}}> "show me what your agent knew about X at any point in the past."</em>{' '}
            One <code>SELECT</code> per row, no extra instrumentation.
          </p>

          <h2 id="tldr" className="h2">TL;DR</h2>
          <ul>
            <li>Every <code>Memory</code> row has <code>status</code>, <code>version</code>, and <code>lineage_id</code>.</li>
            <li>When a fact changes, MemGC writes a <em>new</em> row at <code>version + 1</code> with the same <code>lineage_id</code>; the prior row's <code>status</code> flips to <code>archived</code>.</li>
            <li><code>mc.storage.history(lineage_id)</code> returns the full chain (active + archived), ordered by version.</li>
            <li>The default <code>answer()</code> pipeline only reads <code>status='active'</code> rows; archived rows stay queryable for audit.</li>
          </ul>

          <h2 id="lineage" className="h2">Per-row lineage</h2>
          <p>
            The audit chain lives inside the same SQLite table as the rest of the data. No
            separate journal, no second store to keep in sync — three columns on the{' '}
            <code>memory</code> table do the job.
          </p>

          <h3 id="columns" className="h3">The three columns</h3>
          <CodeBlock filename="memgc.schema.Memory" code={memoryStatusCode.code} raw={memoryStatusCode.raw} />
          <ul>
            <li><strong><code>status</code></strong> — <code>'active'</code> or <code>'archived'</code>. The default <code>_recall()</code>, <code>answer()</code>, and <code>dreaming()</code> read only <code>'active'</code>.</li>
            <li><strong><code>version</code></strong> — monotonic counter per lineage, starting at <code>1</code>. Each update produces a new row at <code>version + 1</code>.</li>
            <li><strong><code>lineage_id</code></strong> — shared id across every version of the chain. For a brand-new memory, defaults to the row's own <code>id</code> (chain of length 1).</li>
          </ul>

          <h3 id="updates" className="h3">How updates work</h3>
          <p>
            An update is an <em>insert</em>, not a write-in-place. The new row inherits the
            lineage_id, bumps the version, and starts <code>active</code>; the prior row flips to{' '}
            <code>archived</code> in the same transaction.
          </p>
          <CodeBlock filename="example.py" code={updateFlowCode.code} raw={updateFlowCode.raw} />
          <Callout type="note" title="Why archive instead of update-in-place?">
            Update-in-place destroys the prior value. Archive-on-update preserves it. The cost is
            one extra row per change; the gain is a complete audit trail with zero extra
            instrumentation. Compliance asks "show me what changed when" — your answer is a
            single SELECT.
          </Callout>

          <h3 id="history" className="h3">Reading the chain</h3>
          <p>
            <code>storage.history(lineage_id)</code> returns every version in order. Use it to
            replay the agent's knowledge at any past point — find the row with the largest{' '}
            <code>version</code> whose <code>created_at</code> ≤ the timestamp you care about.
          </p>
          <CodeBlock filename="example.py" code={historyCode.code} raw={historyCode.raw} />

          <h2 id="roadmap" className="h2">Operations log (roadmap)</h2>
          <p>
            v0.3 ships per-row lineage. A second layer — a persistent operations log recording
            every <code>extract</code> / <code>consolidate</code> / <code>dreaming</code> /{' '}
            <code>answer</code> call with its timestamp, duration, and success/error — is on the
            roadmap for v0.4. Until it lands, drive your own logging at the call site:
          </p>
          <CodeBlock
            filename="ad-hoc operations log"
            code={`<span style="color:oklch(0.50 0.14 250)">import</span> logging, time

log = logging.getLogger(<span style="color:oklch(0.55 0.14 30)">"memgc.audit"</span>)

t0 = time.perf_counter()
ans = mc.answer(question)
log.info(<span style="color:oklch(0.55 0.14 30)">"answer"</span>, extra={<span style="color:oklch(0.55 0.14 30)">"question"</span>: question,
    <span style="color:oklch(0.55 0.14 30)">"tokens"</span>: ans.tokens, <span style="color:oklch(0.55 0.14 30)">"elapsed_s"</span>: ans.elapsed_s,
    <span style="color:oklch(0.55 0.14 30)">"n_memories"</span>: <span style="color:#1B1714">len</span>(ans.memories)})`}
            raw={`import logging, time

log = logging.getLogger("memgc.audit")

t0 = time.perf_counter()
ans = mc.answer(question)
log.info("answer", extra={"question": question,
    "tokens": ans.tokens, "elapsed_s": ans.elapsed_s,
    "n_memories": len(ans.memories)})`}
          />

          <h2 id="compliance" className="h2">Compliance posture</h2>
          <p>
            The lineage chain alone answers most of the questions a SOC 2 / ISO 27001 / HIPAA
            audit will ask:
          </p>
          <ul>
            <li>
              <strong>Replay any past state.</strong>{' '}
              <code>storage.history(lineage_id)</code> reconstructs every value the row has ever
              held. Combined with <code>created_at</code> you can answer "what did the agent know
              about X on Tuesday at 3pm."
            </li>
            <li>
              <strong>Data residency.</strong> Everything stays in the SQLite file (Tier 1) or
              your Postgres database (Tier 2 roadmap). No external service, no background
              phoning home.
            </li>
            <li>
              <strong>Auditable forgetting.</strong> <code>dreaming()</code>'s decay score is
              deterministic — given the same row + weights + threshold, the same archive decision
              is reproducible. No LLM-as-judge non-determinism. Archived rows are queryable, not
              destroyed.
            </li>
            <li>
              <strong>Verbatim dedup.</strong> Every row carries a SHA-1 content hash. Re-running{' '}
              <code>extract()</code> on the same input is idempotent at insert time.
            </li>
          </ul>
          <Callout type="note" title="What we don't claim">
            MemGC isn't itself SOC 2 certified — it's a library, not a service. What ships is the
            <em> primitives</em> a SOC 2 environment needs. Wiring them into your audit pipeline
            is your job; we just guarantee the primitives behave the way they're documented.
          </Callout>

          <Feedback />
          <PageFoot
            prev={{ label: 'API reference', href: 'api.html' }}
            next={{ label: 'LoCoMo benchmark', href: 'locomo.html' }}
          />
        </article>
        <TOC items={tocItems} />
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<Audit />);
