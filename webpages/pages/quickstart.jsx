// Quickstart — uv add agentgc + first call
function Quickstart() {
  const shell = useShell();
  const tocItems = [
    { id: 'install', label: 'Install' },
    { id: 'import', label: 'Import & smoke test' },
    { id: 'first', label: 'Your first AgentGC handle' },
    { id: 'extract', label: 'Extract a memory' },
    { id: 'retrieve', label: 'Retrieve memories' },
    { id: 'consolidate', label: 'Consolidate a log' },
    { id: 'sweep', label: 'Sweep stale memories' },
    { id: 'next', label: 'Next steps' },
  ];

  const installCode = {
    code: `<span style="color:#7A6E63"># 1. From scratch with uv (project mode)</span>
<span style="color:#A89B8E">$</span> uv init my-agent <span style="color:#7A6E63">&amp;&amp;</span> <span style="color:#A89B8E">cd</span> my-agent
<span style="color:#A89B8E">$</span> uv add agentgc

<span style="color:#7A6E63"># 2. Or one-off in any venv</span>
<span style="color:#A89B8E">$</span> uv venv <span style="color:#7A6E63">&amp;&amp;</span> <span style="color:#A89B8E">source</span> .venv/bin/activate
<span style="color:#A89B8E">$</span> uv pip install agentgc`,
    raw: `# 1. From scratch with uv (project mode)
$ uv init my-agent && cd my-agent
$ uv add agentgc

# 2. Or one-off in any venv
$ uv venv && source .venv/bin/activate
$ uv pip install agentgc`,
  };

  const importCode = {
    code: `<span style="color:#A89B8E">$</span> uv run python -c <span style="color:oklch(0.62 0.14 45)">"import agentgc; print(agentgc.__version__); print(agentgc.AgentGC.open)"</span>
version: 0.0.2
<span style="color:#7A6E63">&lt;bound method AgentGc.open of &lt;class 'agentgc.agentgc.agentgc.AgentGc'&gt;&gt;</span>`,
    raw: `$ uv run python -c "import agentgc; print(agentgc.__version__); print(agentgc.AgentGC.open)"
version: 0.0.2
<bound method AgentGc.open of <class 'agentgc.agentgc.agentgc.AgentGc'>>`,
  };

  const handleCode = {
    code: `<span style="color:#7A6E63"># my_agent.py</span>
<span style="color:oklch(0.62 0.14 45)">import</span> asyncio
<span style="color:oklch(0.62 0.14 45)">from</span> agentgc <span style="color:oklch(0.62 0.14 45)">import</span> AgentGC

<span style="color:oklch(0.62 0.14 45)">async</span> <span style="color:oklch(0.62 0.14 45)">def</span> <span style="color:oklch(0.62 0.14 45)">main</span>():
    gc = <span style="color:oklch(0.62 0.14 45)">await</span> AgentGC.open(
        sqlite_url=<span style="color:#A89B8E">"sqlite:///tmp/my-agent.db?mode=rwc"</span>,
        azure_endpoint=<span style="color:#A89B8E">"https://&lt;your&gt;.cognitiveservices.azure.com"</span>,
        azure_api_key=<span style="color:#A89B8E">"&lt;your-azure-key&gt;"</span>,
        azure_deployment=<span style="color:#A89B8E">"gpt-5.5"</span>,
        azure_api_version=<span style="color:#A89B8E">"2025-04-01-preview"</span>,
        model=<span style="color:#A89B8E">"gpt-5.5"</span>,
    )
    <span style="color:#7A6E63"># gc is now ready — every method is async</span>
    <span style="color:oklch(0.62 0.14 45)">return</span> gc

asyncio.run(main())`,
    raw: `# my_agent.py
import asyncio
from agentgc import AgentGC

async def main():
    gc = await AgentGC.open(
        sqlite_url="sqlite:///tmp/my-agent.db?mode=rwc",
        azure_endpoint="https://<your>.cognitiveservices.azure.com",
        azure_api_key="<your-azure-key>",
        azure_deployment="gpt-5.5",
        azure_api_version="2025-04-01-preview",
        model="gpt-5.5",
    )
    return gc

asyncio.run(main())`,
  };

  const extractCode = {
    code: `<span style="color:#7A6E63"># Distill one user turn into a Memory row</span>
mem = <span style="color:oklch(0.62 0.14 45)">await</span> gc.extract(
    scope=<span style="color:#A89B8E">"user:alice"</span>,
    message=<span style="color:#A89B8E">"I prefer dark mode"</span>,
)
<span style="color:oklch(0.62 0.14 45)">if</span> mem:
    print(<span style="color:#A89B8E">f"saved memory </span><span style="color:#A89B8E">{mem.id}</span><span style="color:#A89B8E">: </span><span style="color:#A89B8E">{mem.content}</span><span style="color:#A89B8E">"</span>)
<span style="color:oklch(0.62 0.14 45)">else</span>:
    print(<span style="color:#A89B8E">"LLM judged the message non-durable; nothing saved"</span>)`,
    raw: `# Distill one user turn into a Memory row
mem = await gc.extract(
    scope="user:alice",
    message="I prefer dark mode",
)
if mem:
    print(f"saved memory {mem.id}: {mem.content}")
else:
    print("LLM judged the message non-durable; nothing saved")`,
  };

  const retrieveCode = {
    code: `<span style="color:#7A6E63"># Substring + ranking via Storage::query</span>
rows = <span style="color:oklch(0.62 0.14 45)">await</span> gc.retrieve(
    scope=<span style="color:#A89B8E">"user:alice"</span>,
    query_text=<span style="color:#A89B8E">"dark"</span>,
    limit=<span style="color:#7A6E63">5</span>,
)
<span style="color:oklch(0.62 0.14 45)">for</span> r <span style="color:oklch(0.62 0.14 45)">in</span> rows:
    print(<span style="color:#A89B8E">f"</span><span style="color:#A89B8E">{r.importance:.2f}</span><span style="color:#A89B8E"> </span><span style="color:#A89B8E">{r.content}</span><span style="color:#A89B8E">"</span>)

<span style="color:#7A6E63"># Hybrid recall (vector + BM25) — needs an Embedder; not on the v0.0.2 Python API yet.</span>
<span style="color:#7A6E63"># Use the Rust crate directly until M9b ships the embedder bindings.</span>`,
    raw: `# Substring + ranking via Storage::query
rows = await gc.retrieve(
    scope="user:alice",
    query_text="dark",
    limit=5,
)
for r in rows:
    print(f"{r.importance:.2f} {r.content}")

# Hybrid recall (vector + BM25) — needs an Embedder; not on the v0.0.2 Python API yet.
# Use the Rust crate directly until M9b ships the embedder bindings.`,
  };

  const consolidateCode = {
    code: `<span style="color:#7A6E63"># Compress a noisy 8k-token agent log into a ~140-token YAML state</span>
log = <span style="color:#A89B8E">"""</span>
<span style="color:#A89B8E">[user] I prefer dark mode</span>
<span style="color:#A89B8E">[asst] Got it, switching to dark.</span>
<span style="color:#A89B8E">[user] Also remind me to buy milk on Friday</span>
<span style="color:#A89B8E">... 7,800 more tokens of this ...</span>
<span style="color:#A89B8E">"""</span>

state = <span style="color:oklch(0.62 0.14 45)">await</span> gc.consolidate(agent_id=<span style="color:#A89B8E">"my-agent"</span>, payload=log)
print(state.id)            <span style="color:#7A6E63"># my-agent</span>
print(state.learned_rules) <span style="color:#7A6E63"># [...]</span>
print(state.context_history) <span style="color:#7A6E63"># [{summary, relevance}]</span>`,
    raw: `# Compress a noisy 8k-token agent log into a ~140-token YAML state
log = """
[user] I prefer dark mode
[asst] Got it, switching to dark.
[user] Also remind me to buy milk on Friday
... 7,800 more tokens of this ...
"""

state = await gc.consolidate(agent_id="my-agent", payload=log)
print(state.id)            # my-agent
print(state.learned_rules) # [...]
print(state.context_history) # [{summary, relevance}]`,
  };

  return (
    <div className="app">
      <Topbar section="docs" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="quickstart" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Quickstart</span>
          </div>

          <div className="eyebrow">Getting started · 5 minutes</div>
          <h1 className="h1">Quickstart.</h1>
          <p className="lede">
            Install AgentGC, open a handle, distill your first memory, retrieve it back, compress
            an agent log into a YAML state. Five steps, real Python, no CLI to install.
          </p>

          <Callout type="info" title="What you need">
            Python ≥ 3.10, an Azure OpenAI deployment (or one of the other LLM providers), and ~5
            minutes. <code>uv</code> recommended; <code>pip</code> works too.
          </Callout>

          <h2 id="install" className="h2">1. Install</h2>
          <p>
            <code>agentgc</code> ships as a single 4.8 MB wheel on PyPI. Pre-built for macOS
            (arm64 + x86_64), Linux x86_64 (manylinux2014), and Windows x64.
          </p>
          <CodeBlock filename="bash" code={installCode.code} raw={installCode.raw} />

          <h2 id="import" className="h2">2. Import & smoke test</h2>
          <CodeBlock filename="bash" code={importCode.code} raw={importCode.raw} />
          <p>
            If you see <code>version: 0.0.2</code> and a bound method, you're done with install.
            Move on.
          </p>

          <h2 id="first" className="h2">3. Your first AgentGC handle</h2>
          <p>
            <code>AgentGC.open</code> is async — Python's <code>__init__</code> can't be, so we use
            an async factory. Every method on the handle returns a coroutine.
          </p>
          <CodeBlock filename="my_agent.py" code={handleCode.code} raw={handleCode.raw} />

          <Callout type="note" title="Other LLM providers">
            v0.0.2 ships the Azure path on the Python wheel. The Rust crate also has{' '}
            <code>AnthropicClient</code> and <code>OpenAIClient</code> ready to go;
            multi-provider Python bindings land in M9b.
          </Callout>

          <h2 id="extract" className="h2">4. Extract a memory</h2>
          <p>
            <code>extract()</code> sends one user turn to the LLM, asks for the durable atomic
            fact, and stores it as a <code>Memory</code> row. Returns <code>None</code> when the
            LLM judges the message non-durable (e.g. "ok thanks" or pure chitchat).
          </p>
          <CodeBlock filename="my_agent.py" code={extractCode.code} raw={extractCode.raw} />

          <h2 id="retrieve" className="h2">5. Retrieve memories</h2>
          <p>
            <code>retrieve()</code> finds memories whose content matches a substring within the
            scope, ranked by importance and recency. Touching <code>last_accessed</code> on every
            returned row feeds the recall-frequency signal that the next sweep uses.
          </p>
          <CodeBlock filename="my_agent.py" code={retrieveCode.code} raw={retrieveCode.raw} />

          <h2 id="consolidate" className="h2">6. Consolidate a log</h2>
          <p>
            <code>consolidate()</code> is the spearhead. Hand it a noisy 8k-token agent log; it
            returns a structured ~140-token YAML state document with learned rules, the active
            task, and a rolling context history. ~4× compression on real agent transcripts; in the
            cache-trap pricing model it's roughly break-even, but for history-grows pricing it's
            <strong> 81.6× cheaper than naive</strong> averaged across our four scenarios.
          </p>
          <CodeBlock filename="my_agent.py" code={consolidateCode.code} raw={consolidateCode.raw} />

          <h2 id="sweep" className="h2">7. Sweep stale memories</h2>
          <p>
            On a schedule of your choosing — daily, hourly, after every N extracts — call{' '}
            <code>sweep()</code>. Every row's 6-component score is computed; rows below the
            survival threshold get deleted. TTL'd rows die regardless of score. Returns counts:
            scanned / expired / collected.
          </p>

          <Callout type="warn" title="Rust crate has more knobs">
            The Python wheel exposes the four headline operations. The Rust core has <code>retrieve_hybrid</code>,
            <code> dry_sweep</code>, <code>with_persistent_audit_log</code>, and a sweep config
            you can tune. Until M9b plumbs them through, drive the Rust crate directly for those.
          </Callout>

          <h2 id="next" className="h2">Next steps</h2>
          <div className="card-grid">
            <a className="card" href="api.html">
              <div className="card-ico"><Icon name="code" size={16}/></div>
              <h3>API reference</h3>
              <p>Every public type, every method, every error variant.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="audit.html">
              <div className="card-ico"><Icon name="shield" size={16}/></div>
              <h3>Turn on the audit log</h3>
              <p>Persistent forensic record. <code>with_persistent_audit_log()</code> + the SQL table.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="longmemeval.html">
              <div className="card-ico"><Icon name="sparkle" size={16}/></div>
              <h3>See the benchmark</h3>
              <p>R@5 = 0.984 on LongMemEval-S held-out 450. Methodology + reproduction recipe.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
          </div>

          <Feedback />
          <PageFoot
            prev={{ label: 'Introduction', href: 'index.html' }}
            next={{ label: 'API reference', href: 'api.html' }}
          />
        </article>
        <TOC items={tocItems} />
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<Quickstart />);
