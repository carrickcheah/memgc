// Audit & lineage page
function Audit() {
  const shell = useShell();
  const tocItems = [
    { id: 'two-layers', label: 'Two layers of audit' },
    { id: 'lineage', label: 'Per-row lineage' },
    { id: 'log', label: 'Persistent operations log' },
    { id: 'enable', label: 'Enabling the SQL log' },
    { id: 'schema', label: 'Schema' },
    { id: 'api', label: 'Read API' },
    { id: 'compliance', label: 'Compliance posture' },
  ];

  const enableCode = {
    code: `<span style="color:oklch(0.62 0.14 45)">use</span> agentgc_core::{AgentGC, storage::SqliteStorage, llm::AzureOpenAIClient};

<span style="color:oklch(0.62 0.14 45)">let</span> gc = AgentGC::<span style="color:#1B1714">new</span>(storage, llm, <span style="color:#A89B8E">"gpt-5.5"</span>)
    .with_audit_log(<span style="color:#7A6E63">1000</span>)            <span style="color:#7A6E63">// in-memory ring buffer (live UI tail)</span>
    .with_persistent_audit_log();  <span style="color:#7A6E63">// SQL log (forensic record)</span>

<span style="color:#7A6E63">// Both are independent — call either, both, or neither.</span>`,
    raw: `use agentgc_core::{AgentGC, storage::SqliteStorage, llm::AzureOpenAIClient};

let gc = AgentGC::new(storage, llm, "gpt-5.5")
    .with_audit_log(1000)            // in-memory ring buffer (live UI tail)
    .with_persistent_audit_log();  // SQL log (forensic record)

// Both are independent — call either, both, or neither.`,
  };

  const schemaCode = {
    code: `<span style="color:oklch(0.62 0.14 45)">CREATE TABLE</span> agentgc_audit_log (
    id           <span style="color:oklch(0.62 0.14 45)">INTEGER PRIMARY KEY</span> AUTOINCREMENT,
    op           <span style="color:oklch(0.62 0.14 45)">TEXT</span>    NOT NULL,        <span style="color:#7A6E63">-- "extract" / "retrieve" / "consolidate" / "sweep" / etc.</span>
    scope_or_id  <span style="color:oklch(0.62 0.14 45)">TEXT</span>    NOT NULL,        <span style="color:#7A6E63">-- target scope or memory/lineage id</span>
    at_ms        <span style="color:oklch(0.62 0.14 45)">INTEGER</span> NOT NULL,        <span style="color:#7A6E63">-- unix epoch ms</span>
    duration_ms  <span style="color:oklch(0.62 0.14 45)">INTEGER</span> NOT NULL,
    ok           <span style="color:oklch(0.62 0.14 45)">INTEGER</span> NOT NULL,        <span style="color:#7A6E63">-- 0 / 1</span>
    error_msg    <span style="color:oklch(0.62 0.14 45)">TEXT</span>                      <span style="color:#7A6E63">-- nullable; populated only when ok = 0</span>
);

<span style="color:oklch(0.62 0.14 45)">CREATE INDEX</span> idx_agentgc_audit_log_at
    <span style="color:oklch(0.62 0.14 45)">ON</span> agentgc_audit_log(at_ms <span style="color:oklch(0.62 0.14 45)">DESC</span>);

<span style="color:oklch(0.62 0.14 45)">CREATE INDEX</span> idx_agentgc_audit_log_scope_op_at
    <span style="color:oklch(0.62 0.14 45)">ON</span> agentgc_audit_log(scope_or_id, op, at_ms <span style="color:oklch(0.62 0.14 45)">DESC</span>);`,
    raw: `CREATE TABLE agentgc_audit_log (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    op           TEXT    NOT NULL,        -- "extract" / "retrieve" / "consolidate" / "sweep" / etc.
    scope_or_id  TEXT    NOT NULL,        -- target scope or memory/lineage id
    at_ms        INTEGER NOT NULL,        -- unix epoch ms
    duration_ms  INTEGER NOT NULL,
    ok           INTEGER NOT NULL,        -- 0 / 1
    error_msg    TEXT                      -- nullable; populated only when ok = 0
);

CREATE INDEX idx_agentgc_audit_log_at
    ON agentgc_audit_log(at_ms DESC);

CREATE INDEX idx_agentgc_audit_log_scope_op_at
    ON agentgc_audit_log(scope_or_id, op, at_ms DESC);`,
  };

  const readCode = {
    code: `<span style="color:#7A6E63">// Read newest 100 entries</span>
<span style="color:oklch(0.62 0.14 45)">let</span> entries = gc.persistent_audit_log(<span style="color:#7A6E63">100</span>, <span style="color:oklch(0.62 0.14 45)">None</span>).<span style="color:oklch(0.62 0.14 45)">await</span>?;

<span style="color:#7A6E63">// Page 2 — entries older than the cursor (the at_ms of the last row from page 1)</span>
<span style="color:oklch(0.62 0.14 45)">let</span> cursor = entries.last().<span style="color:#1B1714">unwrap</span>().at.<span style="color:#1B1714">timestamp_millis</span>();
<span style="color:oklch(0.62 0.14 45)">let</span> older = gc.persistent_audit_log(<span style="color:#7A6E63">100</span>, <span style="color:oklch(0.62 0.14 45)">Some</span>(cursor)).<span style="color:oklch(0.62 0.14 45)">await</span>?;

<span style="color:#7A6E63">// Each entry is an AuditEntry:</span>
<span style="color:oklch(0.62 0.14 45)">pub struct</span> AuditEntry {
    <span style="color:oklch(0.62 0.14 45)">pub</span> op: &amp;<span style="color:oklch(0.62 0.14 45)">'static</span> <span style="color:oklch(0.62 0.14 45)">str</span>,           <span style="color:#7A6E63">// e.g. "extract"</span>
    <span style="color:oklch(0.62 0.14 45)">pub</span> scope_or_id: String,
    <span style="color:oklch(0.62 0.14 45)">pub</span> at: DateTime&lt;Utc&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> duration_ms: u64,
    <span style="color:oklch(0.62 0.14 45)">pub</span> ok: bool,
    <span style="color:oklch(0.62 0.14 45)">pub</span> error_msg: Option&lt;String&gt;,
}`,
    raw: `// Read newest 100 entries
let entries = gc.persistent_audit_log(100, None).await?;

// Page 2 — entries older than the cursor (the at_ms of the last row from page 1)
let cursor = entries.last().unwrap().at.timestamp_millis();
let older = gc.persistent_audit_log(100, Some(cursor)).await?;

// Each entry is an AuditEntry:
pub struct AuditEntry {
    pub op: &'static str,           // e.g. "extract"
    pub scope_or_id: String,
    pub at: DateTime<Utc>,
    pub duration_ms: u64,
    pub ok: bool,
    pub error_msg: Option<String>,
}`,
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

          <div className="eyebrow">Concepts · v0.0.2</div>
          <h1 className="h1">Audit & <em>lineage.</em></h1>
          <p className="lede">
            Two layers of forensic record. The first is automatic — every memory carries a version
            chain. The second is opt-in — every operation can persist to a SQL audit log. Together
            they answer the compliance review's hardest question:{' '}
            <em style={{color:'var(--ink-3)', fontStyle:'italic'}}> "show me what your agent knew on Tuesday at 3pm, and what it did about it."</em>
          </p>

          <h2 id="two-layers" className="h2">Two layers of audit</h2>
          <p>
            The two layers answer different questions and have different costs:
          </p>

          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}></th>
                  <th style={{padding:'10px 14px'}}>Per-row lineage</th>
                  <th style={{padding:'10px 14px'}}>Persistent operations log</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13}}>
                {[
                  ['Question it answers', 'What did the row say at version N?', 'What operations ran when?'],
                  ['Granularity', 'Per memory', 'Per operation'],
                  ['Storage', 'agentgc_memories table', 'agentgc_audit_log table'],
                  ['Default state', 'Always on', 'Off — opt in via with_persistent_audit_log()'],
                  ['Cost per write', 'Free (already in the schema)', '~1-3 ms SQLite, 5-15 ms Postgres'],
                  ['Read API', 'gc.history(lineage_id)', 'gc.persistent_audit_log(limit, before)'],
                ].map(([k, lin, log]) => (
                  <tr key={k} style={{borderBottom:'1px solid var(--line)'}}>
                    <td style={{padding:'10px 14px 10px 0', color:'var(--ink-3)', fontSize:12.5}}>{k}</td>
                    <td style={{padding:'10px 14px'}}>{lin}</td>
                    <td style={{padding:'10px 14px'}}>{log}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </figure>

          <h2 id="lineage" className="h2">Per-row lineage</h2>
          <p>
            Every <code>Memory</code> row carries three columns that together form an audit chain:
          </p>
          <ul>
            <li><strong><code>status</code></strong> — <code>active</code>, <code>archived</code>, or <code>deleted</code>. The default <code>query()</code> returns Active rows only.</li>
            <li><strong><code>version</code></strong> — monotonic counter starting at 1. Each update produces a new row at <code>version + 1</code>.</li>
            <li><strong><code>lineage_id</code></strong> — shared identifier across every version of the chain. For a brand-new memory, defaults to the row's own id (chain of length 1).</li>
          </ul>
          <p>
            When a memory is updated, AgentGC inserts a <em>new row</em> with the same{' '}
            <code>lineage_id</code>, the next <code>version</code> number, and{' '}
            <code>status = 'active'</code>; the prior row gets flipped to <code>archived</code>.
            A partial unique index on <code>(lineage_id, status='active')</code> enforces "at
            most one active row per lineage" at the database level.
          </p>
          <p>
            <code>history(lineage_id)</code> returns every version (Active + Archived + Deleted)
            ordered by <code>version</code> ascending. This is the answer to "what did the
            agent know about X at any point in the past?"
          </p>

          <Callout type="note" title="Why archive instead of update-in-place">
            An update-in-place destroys the prior value. Archive-on-update preserves it. The cost
            is one extra row per change; the gain is a complete audit trail with no extra
            instrumentation. Compliance asks "show me what changed when" — your answer is a
            single SELECT.
          </Callout>

          <h2 id="log" className="h2">Persistent operations log</h2>
          <p>
            The lineage chain answers "what changed". The operations log answers{' '}
            <em>"who did what when"</em>. Every public method on the <code>AgentGC</code> handle
            (<code>extract</code>, <code>retrieve</code>, <code>retrieve_hybrid</code>,{' '}
            <code>consolidate</code>, <code>sweep</code>) records an entry after returning.
          </p>
          <p>
            Two sinks, configured independently:
          </p>
          <ol>
            <li>
              <strong>In-memory ring buffer</strong> — opt-in via{' '}
              <code>with_audit_log(1000)</code>. Fast (microseconds), bounded, cleared on
              process restart. Ideal for live UI tailing.
            </li>
            <li>
              <strong>Persistent SQL log</strong> — opt-in via{' '}
              <code>with_persistent_audit_log()</code>. Survives restarts, queryable
              after-the-fact, paginatable. The forensic record. ~1-3 ms per op on SQLite, 5-15 ms
              on Postgres remote.
            </li>
          </ol>

          <h2 id="enable" className="h2">Enabling the SQL log</h2>
          <CodeBlock filename="rust" code={enableCode.code} raw={enableCode.raw} />

          <Callout type="info" title="Schema migration is automatic">
            On first <code>SqliteStorage::open</code> the migration creates the{' '}
            <code>agentgc_audit_log</code> table if it doesn't exist. Same for{' '}
            <code>PostgresStorage::open</code>. No manual schema step.
          </Callout>

          <h2 id="schema" className="h2">Schema</h2>
          <p>SQLite shape (Postgres mirrors with BIGSERIAL / BOOLEAN):</p>
          <CodeBlock filename="migrations/sqlite/20260507000001_audit_log.sql" code={schemaCode.code} raw={schemaCode.raw} />

          <p>
            Two indexes cover the dominant access patterns. <code>at_ms DESC</code> for "show me
            the last 100 ops" and "what happened between 9am and 10am". <code>(scope_or_id, op,
            at_ms)</code> for "every <code>retrieve</code> on scope <code>user:alice</code>{' '}
            yesterday" — the forensic-query shape.
          </p>

          <Callout type="warn" title="What the log does NOT contain">
            We deliberately do <strong>not</strong> log the request payload or the LLM response.
            Two reasons: (1) it would balloon the log into terabytes for any real production
            agent, and (2) it would re-introduce the data-residency concern this whole layer is
            meant to keep clean. The log records that a <code>consolidate</code> happened on
            agent <code>foo</code> and took 3.2 seconds; not what was consolidated.
          </Callout>

          <h2 id="api" className="h2">Read API</h2>
          <CodeBlock filename="rust" code={readCode.code} raw={readCode.raw} />

          <p>
            Pagination is keyset-based via <code>before_at_ms</code>. Pass <code>None</code> for
            the first page. The cursor is the <code>at.timestamp_millis()</code> of the last row
            from the previous page. <code>(at_ms DESC, id DESC)</code> ordering means the cursor
            is unambiguous even when ops collide on the same millisecond.
          </p>

          <h2 id="compliance" className="h2">Compliance posture</h2>
          <p>
            Together, the two layers address most of the questions a SOC 2 / ISO 27001 / HIPAA
            audit will ask:
          </p>
          <ul>
            <li><strong>Tamper-evidence</strong>: append-only schema, monotonic <code>id</code>, plus the option to mirror the log to a write-only sink (S3 Object Lock, etc.) at the Storage trait level.</li>
            <li><strong>Replay any past state</strong>: <code>history(lineage_id)</code> + the audit log together let you reconstruct what the agent saw + did at any point.</li>
            <li><strong>Data-residency</strong>: everything stays inside the Storage backend you already chose. No external service, no egress.</li>
            <li><strong>Auditable forgetting</strong>: the GC step's score is deterministic (<code>ScoreBreakdown</code>) — given the same row + config, the same delete decision is reproducible. No LLM-as-judge non-determinism.</li>
          </ul>

          <Callout type="note" title="What we don't claim">
            AgentGC isn't itself SOC 2 certified — it's a library, not a service. What we ship is
            the <em>primitives</em> a SOC 2 environment needs. Wiring them into your audit
            pipeline is your job; we just guarantee the primitives behave the way they're
            documented.
          </Callout>

          <Feedback />
          <PageFoot
            prev={{ label: 'API reference', href: 'api.html' }}
            next={{ label: 'License', href: 'license.html' }}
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
