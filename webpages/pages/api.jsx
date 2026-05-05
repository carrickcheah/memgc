// API reference page
function Api() {
  const shell = useShell();
  const tocItems = [
    { id: 'overview', label: 'Overview' },
    { id: 'agentgc', label: 'AgentGC handle' },
    { id: 'agentgc-open', label: 'open()', level: 3 },
    { id: 'agentgc-extract', label: 'extract()', level: 3 },
    { id: 'agentgc-retrieve', label: 'retrieve()', level: 3 },
    { id: 'agentgc-retrieve-hybrid', label: 'retrieve_hybrid()', level: 3 },
    { id: 'agentgc-consolidate', label: 'consolidate()', level: 3 },
    { id: 'agentgc-sweep', label: 'sweep()', level: 3 },
    { id: 'memory', label: 'Memory' },
    { id: 'storage', label: 'Storage trait' },
    { id: 'embedder', label: 'Embedder trait' },
    { id: 'errors', label: 'Errors' },
  ];

  const memoryShape = {
    code: `<span style="color:oklch(0.62 0.14 45)">pub struct</span> <span style="color:#1B1714"><strong>Memory</strong></span> {
    <span style="color:oklch(0.62 0.14 45)">pub</span> id: Uuid,
    <span style="color:oklch(0.62 0.14 45)">pub</span> scope: String,
    <span style="color:oklch(0.62 0.14 45)">pub</span> content: String,
    <span style="color:oklch(0.62 0.14 45)">pub</span> importance: f64,
    <span style="color:oklch(0.62 0.14 45)">pub</span> tags: Vec&lt;String&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> created_at: DateTime&lt;Utc&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> last_accessed: Option&lt;DateTime&lt;Utc&gt;&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> ttl_seconds: Option&lt;i64&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> embedding: Option&lt;Vec&lt;f32&gt;&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> metadata: serde_json::Value,
    <span style="color:#7A6E63">// M7a recall signals</span>
    <span style="color:oklch(0.62 0.14 45)">pub</span> recall_count: u32,
    <span style="color:oklch(0.62 0.14 45)">pub</span> query_hashes: Vec&lt;String&gt;,
    <span style="color:oklch(0.62 0.14 45)">pub</span> recall_days: Vec&lt;NaiveDate&gt;,
    <span style="color:#7A6E63">// M8a content hash + lineage</span>
    <span style="color:oklch(0.62 0.14 45)">pub</span> content_hash: String,
    <span style="color:oklch(0.62 0.14 45)">pub</span> status: MemoryStatus,
    <span style="color:oklch(0.62 0.14 45)">pub</span> version: u32,
    <span style="color:oklch(0.62 0.14 45)">pub</span> lineage_id: Uuid,
}`,
    raw: `pub struct Memory {
    pub id: Uuid,
    pub scope: String,
    pub content: String,
    pub importance: f64,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub last_accessed: Option<DateTime<Utc>>,
    pub ttl_seconds: Option<i64>,
    pub embedding: Option<Vec<f32>>,
    pub metadata: serde_json::Value,
    // M7a recall signals
    pub recall_count: u32,
    pub query_hashes: Vec<String>,
    pub recall_days: Vec<NaiveDate>,
    // M8a content hash + lineage
    pub content_hash: String,
    pub status: MemoryStatus,
    pub version: u32,
    pub lineage_id: Uuid,
}`,
  };

  const storageTrait = {
    code: `<span style="color:oklch(0.62 0.14 45)">pub trait</span> <span style="color:#1B1714"><strong>Storage</strong></span>: Send + Sync {
    <span style="color:oklch(0.62 0.14 45)">fn</span> save(&amp;self, memory: Memory) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;()&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> query(&amp;self, query: &amp;Query) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;Vec&lt;Memory&gt;&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> delete(&amp;self, id: Uuid) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;()&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> touch(&amp;self, id: Uuid, at: DateTime&lt;Utc&gt;) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;...&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> archive(&amp;self, id: Uuid) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;()&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> history(&amp;self, lineage_id: Uuid) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;Vec&lt;Memory&gt;&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> find_by_hash(&amp;self, scope: &amp;str, hash: &amp;str) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;...&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> sweep(&amp;self, config: &amp;SweepConfig) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;SweepStats&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> dry_sweep(&amp;self, config: &amp;SweepConfig) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;Vec&lt;DrySweepRow&gt;&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> search_by_embedding(&amp;self, scope: &amp;str, vec: &amp;[f32], limit: usize) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;...&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> search_by_text(&amp;self, scope: &amp;str, text: &amp;str, limit: usize) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;...&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> append_audit(&amp;self, entry: &amp;AuditEntry) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;()&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> audit_log(&amp;self, limit: usize, before_at_ms: Option&lt;i64&gt;) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;...&gt;;
}`,
    raw: `pub trait Storage: Send + Sync {
    fn save(&self, memory: Memory) -> impl Future<Output = Result<()>>;
    fn query(&self, query: &Query) -> impl Future<Output = Result<Vec<Memory>>>;
    fn delete(&self, id: Uuid) -> impl Future<Output = Result<()>>;
    fn touch(&self, id: Uuid, at: DateTime<Utc>) -> impl Future<...>;
    fn archive(&self, id: Uuid) -> impl Future<Output = Result<()>>;
    fn history(&self, lineage_id: Uuid) -> impl Future<Output = Result<Vec<Memory>>>;
    fn find_by_hash(&self, scope: &str, hash: &str) -> impl Future<...>;
    fn sweep(&self, config: &SweepConfig) -> impl Future<Output = Result<SweepStats>>;
    fn dry_sweep(&self, config: &SweepConfig) -> impl Future<Output = Result<Vec<DrySweepRow>>>;
    fn search_by_embedding(&self, scope: &str, vec: &[f32], limit: usize) -> impl Future<...>;
    fn search_by_text(&self, scope: &str, text: &str, limit: usize) -> impl Future<...>;
    fn append_audit(&self, entry: &AuditEntry) -> impl Future<Output = Result<()>>;
    fn audit_log(&self, limit: usize, before_at_ms: Option<i64>) -> impl Future<...>;
}`,
  };

  const embedderTrait = {
    code: `<span style="color:oklch(0.62 0.14 45)">pub trait</span> <span style="color:#1B1714"><strong>Embedder</strong></span>: Send + Sync {
    <span style="color:oklch(0.62 0.14 45)">fn</span> embed(&amp;self, texts: Vec&lt;String&gt;) -&gt; <span style="color:oklch(0.62 0.14 45)">impl</span> Future&lt;Output = Result&lt;Vec&lt;Vec&lt;f32&gt;&gt;&gt;&gt;;
    <span style="color:oklch(0.62 0.14 45)">fn</span> dimensions(&amp;self) -&gt; usize;
}

<span style="color:#7A6E63">// Three first-class impls + a mock</span>
OpenAIEmbedder::<span style="color:#1B1714">new</span>(api_key, model, dimensions)
AzureOpenAIEmbedder::<span style="color:#1B1714">new</span>(api_key, endpoint, deployment, api_version, dimensions)
VoyageEmbedder::<span style="color:#1B1714">new</span>(api_key, model, dimensions)
MockEmbedder::<span style="color:#1B1714">new</span>(canned_responses, dimensions)`,
    raw: `pub trait Embedder: Send + Sync {
    fn embed(&self, texts: Vec<String>) -> impl Future<Output = Result<Vec<Vec<f32>>>>;
    fn dimensions(&self) -> usize;
}

// Three first-class impls + a mock
OpenAIEmbedder::new(api_key, model, dimensions)
AzureOpenAIEmbedder::new(api_key, endpoint, deployment, api_version, dimensions)
VoyageEmbedder::new(api_key, model, dimensions)
MockEmbedder::new(canned_responses, dimensions)`,
  };

  return (
    <div className="app">
      <Topbar section="api" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="api" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>API Reference</span>
          </div>

          <div className="eyebrow">API · v0.0.2</div>
          <h1 className="h1">API Reference.</h1>
          <p className="lede">
            The complete public surface of <code>agentgc-core</code>. Six top-level operations on
            the <code>AgentGC</code> handle, three pluggable traits (Storage / LLM / Embedder),
            and a handful of supporting types. The Python wheel exposes a strict subset; the Rust
            crate has the full surface.
          </p>

          <Callout type="info" title="Two surfaces, one library">
            The Rust API (<code>use agentgc_core::*</code>) is the source of truth. The Python wheel
            (<code>uv add agentgc</code>) re-exports a curated subset via uniffi. Both share the
            same on-disk schema; you can drive a SQLite file from one and read it from the other.
          </Callout>

          <h2 id="overview" className="h2">Overview</h2>
          <p>The library has four "buckets" of public types:</p>
          <ul>
            <li><strong>Top-level</strong>: <code>AgentGC</code> handle, <code>AgentError</code>, <code>AuditEntry</code></li>
            <li><strong>Memory</strong>: <code>Memory</code>, <code>MemoryStatus</code>, <code>ScoreWeights</code>, <code>ScoreBreakdown</code>, <code>TagFrequency</code>, <code>Query</code></li>
            <li><strong>Storage</strong>: <code>Storage</code> trait + <code>SqliteStorage</code> / <code>PostgresStorage</code> / <code>InMemoryStorage</code> + <code>SweepConfig</code>, <code>SweepStats</code>, <code>SweepAction</code>, <code>DrySweepRow</code></li>
            <li><strong>LLM/Embedder</strong>: <code>LlmClient</code> / <code>Embedder</code> traits, three impls each, plus mocks</li>
          </ul>

          <h2 id="agentgc" className="h2">AgentGC handle</h2>
          <p>
            The recommended entry point. Wraps a <code>Storage</code>, an <code>LlmClient</code>,
            an optional <code>Governor</code>, an optional in-memory audit ring buffer, and an
            opt-in persistent SQL audit log.
          </p>

          <h3 id="agentgc-open" className="h3">open() <span style={{fontFamily:'var(--font-mono)', fontSize:13, color:'var(--ink-3)'}}>(Python factory)</span></h3>
          <p>
            Async constructor that opens the SQLite database (running migrations on first use),
            builds the LLM client, and returns a ready handle. Python's <code>__init__</code>{' '}
            cannot be async, so we expose it as a factory.
          </p>

          <h3 id="agentgc-extract" className="h3">extract(scope, message) → Option&lt;Memory&gt;</h3>
          <p>
            Distill one user turn into a <code>Memory</code> row. Returns <code>None</code> when
            the LLM judges the message non-durable. Gated by the governor when one is attached.
            Six injection patterns rejected before storage.
          </p>

          <h3 id="agentgc-retrieve" className="h3">retrieve(scope, query_text, limit) → Vec&lt;Memory&gt;</h3>
          <p>
            Substring-match retrieval with importance + recency ranking. Touches{' '}
            <code>last_accessed</code> on every returned row to feed the recall-frequency signal.
            Not gated.
          </p>

          <h3 id="agentgc-retrieve-hybrid" className="h3">retrieve_hybrid(embedder, scope, query_text, config) → Vec&lt;Memory&gt;</h3>
          <p>
            Vector cosine + BM25 lexical, ID-merged. Runs both channels concurrently via{' '}
            <code>tokio::join!</code>. <code>RetrieveConfig</code> exposes
            <code> vector_weight</code> (default 0.6), <code>bm25_weight</code> (default 0.4),
            and <code>candidate_multiplier</code> (default 3). Rust crate only in v0.0.2; Python
            bindings land in M9b.
          </p>

          <h3 id="agentgc-consolidate" className="h3">consolidate(agent_id, payload) → AgentState</h3>
          <p>
            The spearhead. Compresses a noisy 8k-token agent log into a structured ~140-token
            YAML state document — <code>id</code>, <code>last_gc_timestamp</code>,{' '}
            <code>learned_rules</code>, <code>active_task</code>, <code>context_history</code>.
            Wraps retrieved memories in <code>&lt;relevant-memories&gt;</code> tags with
            closing-tag escape so user content can't break out into the system prompt. Middle-
            truncates payloads above 50k tokens (UTF-8 codepoint aware). Gated.
          </p>

          <h3 id="agentgc-sweep" className="h3">sweep(config) → SweepStats</h3>
          <p>
            Score every active row under <code>config</code>, delete those at or below the
            survival threshold, also delete TTL-expired rows when <code>enforce_ttl</code> is
            true. Returns <code>(scanned, expired, collected)</code>.
            <code>dry_sweep()</code> returns the same classification without actually deleting.
            Not gated.
          </p>

          <h2 id="memory" className="h2">Memory</h2>
          <p>The core row type. Every field is part of the public schema.</p>
          <CodeBlock filename="agentgc_core::memory" code={memoryShape.code} raw={memoryShape.raw} />

          <p>
            <code>scope</code> is the partition key — every retrieve query starts with a scope,
            and rows in different scopes can't see each other. <code>importance</code> is in
            <code> [0, 1]</code>; the constructor clamps + NaN-guards it. <code>embedding</code>{' '}
            is optional <code>f32</code> floats in caller-determined dimensions; the caller is
            responsible for matching the storage's column width.
          </p>
          <p>
            <code>recall_count</code>, <code>query_hashes</code>, and <code>recall_days</code> are
            the three recall signals that feed the sweep score's frequency, diversity, and
            consolidation components.
            <code> content_hash</code> is SHA-1 hex (40 chars) used for verbatim dedup.
            <code> (status, version, lineage_id)</code> together form the version chain — see{' '}
            <a className="inline" href="audit.html">Audit & lineage</a>.
          </p>

          <h2 id="storage" className="h2">Storage trait</h2>
          <p>
            Every storage adapter implements one trait. Three first-class adapters ship in-tree:
            <code> SqliteStorage</code>, <code>PostgresStorage</code>, <code>InMemoryStorage</code>.
            All three pass the same ~70-test contract suite, byte-identical.
          </p>
          <CodeBlock filename="agentgc_core::storage" code={storageTrait.code} raw={storageTrait.raw} />

          <Callout type="note" title="Native AFIT, no async-trait">
            Methods use Rust 1.95's native Async-Fn-In-Trait. No <code>#[async_trait]</code> macro
            overhead, no <code>Box&lt;Future&gt;</code> per call. The trait is{' '}
            <code>Send + Sync</code> so it composes cleanly with <code>Arc</code> and
            <code> tokio::spawn</code>.
          </Callout>

          <h2 id="embedder" className="h2">Embedder trait</h2>
          <p>
            Async + batch. Send <code>Vec&lt;String&gt;</code> in, get{' '}
            <code>Vec&lt;Vec&lt;f32&gt;&gt;</code> back in the same order.
          </p>
          <CodeBlock filename="agentgc_core::llm::embedder" code={embedderTrait.code} raw={embedderTrait.raw} />

          <h2 id="errors" className="h2">Errors</h2>
          <p>
            All errors flow through the top-level <code>AgentError</code> enum:
          </p>
          <ul>
            <li><code>AgentError::Governor</code> — rate-limit, cap exceeded, license invalid</li>
            <li><code>AgentError::Extract</code> — extract failed (LLM, storage, validation)</li>
            <li><code>AgentError::Retrieve</code> — retrieve failed</li>
            <li><code>AgentError::Consolidate</code> — consolidation failed</li>
            <li><code>AgentError::Storage</code> — direct storage call failed (sweep, archive)</li>
          </ul>
          <p>
            The Python wheel maps these to <code>AgentError</code> with a flat variant tag so you
            can <code>try / except AgentError</code> and inspect the variant.
          </p>

          <Feedback />
          <PageFoot
            prev={{ label: 'Quickstart', href: 'quickstart.html' }}
            next={{ label: 'Audit & lineage', href: 'audit.html' }}
          />
        </article>
        <TOC items={tocItems} />
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<Api />);
