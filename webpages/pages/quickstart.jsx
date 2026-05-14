// Quickstart — uv add memgc + first call
function Quickstart() {
  const shell = useShell();
  const tocItems = [
    { id: 'install', label: 'Install' },
    { id: 'smoke', label: 'Smoke test' },
    { id: 'first', label: 'Your first MemGC handle' },
    { id: 'extract', label: 'Extract memories' },
    { id: 'answer', label: 'Ask a question' },
    { id: 'consolidate', label: 'Consolidate a log' },
    { id: 'dreaming', label: 'Dream stale memories' },
    { id: 'next', label: 'Next steps' },
  ];

  const installCode = {
    code: `<span style="color:#7A6E63"># 1. From scratch with uv (project mode)</span>
<span style="color:#A89B8E">$</span> uv init my-agent <span style="color:#7A6E63">&amp;&amp;</span> <span style="color:#A89B8E">cd</span> my-agent
<span style="color:#A89B8E">$</span> uv add memgc

<span style="color:#7A6E63"># 2. Or one-off in any uv venv</span>
<span style="color:#A89B8E">$</span> uv venv <span style="color:#7A6E63">&amp;&amp;</span> <span style="color:#A89B8E">source</span> .venv/bin/activate
<span style="color:#A89B8E">$</span> uv pip install memgc`,
    raw: `# 1. From scratch with uv (project mode)
$ uv init my-agent && cd my-agent
$ uv add memgc

# 2. Or one-off in any uv venv
$ uv venv && source .venv/bin/activate
$ uv pip install memgc`,
  };

  const smokeCode = {
    code: `<span style="color:#A89B8E">$</span> uv run python -c <span style="color:oklch(0.55 0.14 30)">"import memgc; print(memgc.__version__); print(memgc.MemGC.open)"</span>
0.3.0
<span style="color:#7A6E63">&lt;bound method MemGC.open of &lt;class 'memgc.memgc.MemGC'&gt;&gt;</span>`,
    raw: `$ uv run python -c "import memgc; print(memgc.__version__); print(memgc.MemGC.open)"
0.3.0
<bound method MemGC.open of <class 'memgc.memgc.MemGC'>>`,
  };

  const handleCode = {
    code: `<span style="color:#7A6E63"># my_agent.py</span>
<span style="color:oklch(0.50 0.14 250)">from</span> memgc <span style="color:oklch(0.50 0.14 250)">import</span> MemGC

<span style="color:#7A6E63"># Lazy defaults: local bge-m3 embedder, Azure LLM from .env, local cross-encoder reranker.</span>
<span style="color:#7A6E63"># Override any of them by passing embedder= / llm= / reranker= to .open().</span>
<span style="color:oklch(0.50 0.14 250)">with</span> MemGC.open(<span style="color:oklch(0.55 0.14 30)">"agent.db"</span>) <span style="color:oklch(0.50 0.14 250)">as</span> mc:
    <span style="color:#7A6E63"># mc is ready — every method is synchronous</span>
    ...`,
    raw: `# my_agent.py
from memgc import MemGC

# Lazy defaults: local bge-m3 embedder, Azure LLM from .env, local cross-encoder reranker.
# Override any of them by passing embedder= / llm= / reranker= to .open().
with MemGC.open("agent.db") as mc:
    # mc is ready — every method is synchronous
    ...`,
  };

  const envCode = {
    code: `<span style="color:#7A6E63"># .env at the repo root</span>
<span style="color:oklch(0.50 0.14 250)">AZURE_OPENAI_API_KEY</span>=&lt;your-key&gt;
<span style="color:oklch(0.50 0.14 250)">AZURE_OPENAI_ENDPOINT</span>=https://&lt;resource&gt;.cognitiveservices.azure.com
<span style="color:oklch(0.50 0.14 250)">AZURE_OPENAI_DEPLOYMENT</span>=gpt-5.5
<span style="color:oklch(0.50 0.14 250)">AZURE_OPENAI_API_VERSION</span>=2025-04-01-preview`,
    raw: `# .env at the repo root
AZURE_OPENAI_API_KEY=<your-key>
AZURE_OPENAI_ENDPOINT=https://<resource>.cognitiveservices.azure.com
AZURE_OPENAI_DEPLOYMENT=gpt-5.5
AZURE_OPENAI_API_VERSION=2025-04-01-preview`,
  };

  const extractCode = {
    code: `<span style="color:#7A6E63"># A short transcript — extract pulls atomic facts and dedups by SHA-1.</span>
ids = mc.extract([
    {<span style="color:oklch(0.55 0.14 30)">"role"</span>: <span style="color:oklch(0.55 0.14 30)">"user"</span>, <span style="color:oklch(0.55 0.14 30)">"content"</span>: <span style="color:oklch(0.55 0.14 30)">"I prefer dark mode. Also remind me to call Mom on Friday."</span>},
])
<span style="color:oklch(0.50 0.14 250)">print</span>(ids)
<span style="color:#7A6E63"># ['8b1c…', '9f02…']  — two atomic memories created</span>`,
    raw: `# A short transcript — extract pulls atomic facts and dedups by SHA-1.
ids = mc.extract([
    {"role": "user", "content": "I prefer dark mode. Also remind me to call Mom on Friday."},
])
print(ids)
# ['8b1c…', '9f02…']  — two atomic memories created`,
  };

  const answerCode = {
    code: `<span style="color:#7A6E63"># The spearhead — runs the full PRISM loop (10-13 LLM calls).</span>
ans = mc.answer(<span style="color:oklch(0.55 0.14 30)">"What does the user prefer for theme?"</span>)

<span style="color:oklch(0.50 0.14 250)">print</span>(ans.text)           <span style="color:#7A6E63"># synthesized answer string</span>
<span style="color:oklch(0.50 0.14 250)">print</span>(ans.tokens)         <span style="color:#7A6E63"># {"input": 30421, "output": 87}</span>
<span style="color:oklch(0.50 0.14 250)">print</span>(<span style="color:oklch(0.55 0.14 30)">f"elapsed </span><span style="color:oklch(0.55 0.14 30)">{ans.elapsed_s:.1f}</span><span style="color:oklch(0.55 0.14 30)">s"</span>)

<span style="color:#7A6E63"># Inspect the evidence — the 5-25 memories the Generator wrote from.</span>
<span style="color:oklch(0.50 0.14 250)">for</span> m <span style="color:oklch(0.50 0.14 250)">in</span> ans.memories:
    <span style="color:oklch(0.50 0.14 250)">print</span>(<span style="color:oklch(0.55 0.14 30)">f"[</span><span style="color:oklch(0.55 0.14 30)">{m.speaker}</span><span style="color:oklch(0.55 0.14 30)">|</span><span style="color:oklch(0.55 0.14 30)">{m.date}</span><span style="color:oklch(0.55 0.14 30)">] </span><span style="color:oklch(0.55 0.14 30)">{m.text}</span><span style="color:oklch(0.55 0.14 30)">"</span>)`,
    raw: `# The spearhead — runs the full PRISM loop (10-13 LLM calls).
ans = mc.answer("What does the user prefer for theme?")

print(ans.text)           # synthesized answer string
print(ans.tokens)         # {"input": 30421, "output": 87}
print(f"elapsed {ans.elapsed_s:.1f}s")

# Inspect the evidence — the 5-25 memories the Generator wrote from.
for m in ans.memories:
    print(f"[{m.speaker}|{m.date}] {m.text}")`,
  };

  const consolidateCode = {
    code: `<span style="color:#7A6E63"># Compress a noisy log into a dense YAML AgentState snapshot.</span>
yaml = mc.consolidate([
    {<span style="color:oklch(0.55 0.14 30)">"role"</span>: <span style="color:oklch(0.55 0.14 30)">"user"</span>,      <span style="color:oklch(0.55 0.14 30)">"content"</span>: <span style="color:oklch(0.55 0.14 30)">"I prefer dark mode"</span>},
    {<span style="color:oklch(0.55 0.14 30)">"role"</span>: <span style="color:oklch(0.55 0.14 30)">"assistant"</span>, <span style="color:oklch(0.55 0.14 30)">"content"</span>: <span style="color:oklch(0.55 0.14 30)">"Got it, switching to dark."</span>},
    {<span style="color:oklch(0.55 0.14 30)">"role"</span>: <span style="color:oklch(0.55 0.14 30)">"user"</span>,      <span style="color:oklch(0.55 0.14 30)">"content"</span>: <span style="color:oklch(0.55 0.14 30)">"Remind me to buy milk on Friday."</span>},
    <span style="color:#7A6E63"># ... 7,800 more tokens of this ...</span>
])

<span style="color:oklch(0.50 0.14 250)">print</span>(yaml)
<span style="color:#7A6E63"># id: my-agent
# learned_rules:
#   - prefers dark UI themes
# active_task: shopping reminder for Friday
# context_history:
#   - {summary: ..., relevance: 0.9}</span>`,
    raw: `# Compress a noisy log into a dense YAML AgentState snapshot.
yaml = mc.consolidate([
    {"role": "user",      "content": "I prefer dark mode"},
    {"role": "assistant", "content": "Got it, switching to dark."},
    {"role": "user",      "content": "Remind me to buy milk on Friday."},
    # ... 7,800 more tokens of this ...
])

print(yaml)
# id: my-agent
# learned_rules:
#   - prefers dark UI themes
# active_task: shopping reminder for Friday
# context_history:
#   - {summary: ..., relevance: 0.9}`,
  };

  const dreamingCode = {
    code: `<span style="color:#7A6E63"># Preview first — dry_run computes the score and decision without writing.</span>
preview = mc.dreaming(threshold=<span style="color:#7A6E63">0.05</span>, dry_run=<span style="color:#1B1714">True</span>)
<span style="color:oklch(0.50 0.14 250)">print</span>(preview)
<span style="color:#7A6E63"># dreaming (dry-run): scanned=4231 archived=312 kept=3919 elapsed=0.84s (threshold=0.05 half_life=30.0d)</span>

<span style="color:#7A6E63"># Happy with the count? Run for real.</span>
stats = mc.dreaming(threshold=<span style="color:#7A6E63">0.05</span>)
<span style="color:oklch(0.50 0.14 250)">print</span>(<span style="color:oklch(0.55 0.14 30)">f"archived </span><span style="color:oklch(0.55 0.14 30)">{stats.archived}</span><span style="color:oklch(0.55 0.14 30)"> rows"</span>)`,
    raw: `# Preview first — dry_run computes the score and decision without writing.
preview = mc.dreaming(threshold=0.05, dry_run=True)
print(preview)
# dreaming (dry-run): scanned=4231 archived=312 kept=3919 elapsed=0.84s (threshold=0.05 half_life=30.0d)

# Happy with the count? Run for real.
stats = mc.dreaming(threshold=0.05)
print(f"archived {stats.archived} rows")`,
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
            Install MemGC, open a handle, extract your first memory, call <code>answer()</code>,
            compress a log into a YAML snapshot, run a dreaming. Pure Python, sync API, no CLI to
            install.
          </p>

          <Callout type="info" title="What you need">
            Python ≥ 3.10, <code>uv</code>, and an Azure OpenAI deployment (or any{' '}
            <code>LlmClient</code>-compatible backend you inject). The first call downloads two
            local models (<code>bge-m3</code> embedder + <code>bge-reranker-v2-m3</code>) — about
            ~3 GB total, cached to <code>~/.cache/huggingface</code>.
          </Callout>

          <h2 id="install" className="h2">1. Install</h2>
          <p>
            <code>memgc</code> ships as a pure-Python package on PyPI. Use <code>uv</code> —{' '}
            <code>pip</code> works in a uv venv too, but the project standard is{' '}
            <code>uv add</code> / <code>uv run</code>.
          </p>
          <CodeBlock filename="bash" code={installCode.code} raw={installCode.raw} />

          <h2 id="smoke" className="h2">2. Smoke test</h2>
          <CodeBlock filename="bash" code={smokeCode.code} raw={smokeCode.raw} />
          <p>
            If you see a version string and a bound method, you're done with install.
            Move on.
          </p>

          <h2 id="first" className="h2">3. Your first MemGC handle</h2>
          <p>
            <code>MemGC.open(path)</code> is synchronous and returns a handle. Wrap it in a{' '}
            <code>with</code> block so the SQLite connection closes cleanly when you're done.
          </p>
          <CodeBlock filename="my_agent.py" code={handleCode.code} raw={handleCode.raw} />
          <p>
            The defaults lazy-load on first use: <code>BgeEmbedder</code> for embeddings,{' '}
            <code>AzureOpenAIClient.from_env()</code> for the LLM,{' '}
            <code>CrossEncoderReranker</code> for the reranker. Set the Azure env vars in a{' '}
            <code>.env</code> at the repo root:
          </p>
          <CodeBlock filename=".env" code={envCode.code} raw={envCode.raw} />

          <h2 id="extract" className="h2">4. Extract memories</h2>
          <p>
            <code>extract()</code> sends the transcript to the LLM, asks for the durable atomic
            facts, dedups by SHA-1 content hash, tags entities, and stores the new rows. Returns
            the ids it created (empty list if nothing was durable).
          </p>
          <CodeBlock filename="my_agent.py" code={extractCode.code} raw={extractCode.raw} />

          <h2 id="answer" className="h2">5. Ask a question</h2>
          <p>
            <code>answer()</code> is the spearhead. One call runs the full PRISM loop (10-13 LLM
            calls) and returns an <code>Answer</code> with the synthesized text plus the
            supporting evidence. Wall time on Azure GPT-5.5: typically ~40-80 seconds per
            question.
          </p>
          <CodeBlock filename="my_agent.py" code={answerCode.code} raw={answerCode.raw} />
          <Callout type="note" title="Want to see what's happening?">
            Pass <code>verbose=True</code> to <code>mc.answer()</code> and the per-step trace
            (Analyzer / Recall / Selector ⇔ Adder / Generator / Verifier) prints to stderr.{' '}
            <code>trace_path=</code> dumps the full JSON trace to disk for offline analysis.{' '}
            <a className="inline" href="flow.html">See what each step does →</a>
          </Callout>

          <h2 id="consolidate" className="h2">6. Consolidate a log</h2>
          <p>
            <code>consolidate()</code> compresses a conversation into a dense YAML AgentState
            snapshot — learned rules, active task, rolling context history. Roughly 4× compression
            on real agent transcripts. The YAML is the contract; the return is a plain string you
            can drop into the next turn's system prompt.
          </p>
          <CodeBlock filename="my_agent.py" code={consolidateCode.code} raw={consolidateCode.raw} />

          <h2 id="dreaming" className="h2">7. Dream stale memories</h2>
          <p>
            On a schedule of your choosing — daily, hourly, after every N extracts — call{' '}
            <code>dreaming()</code>. Every row's 4-component weighted score is computed; rows below
            the threshold get archived (status flips to <code>archived</code>, the row is not
            destroyed). Always preview with <code>dry_run=True</code> the first time you tune the
            threshold against a real corpus.
          </p>
          <CodeBlock filename="my_agent.py" code={dreamingCode.code} raw={dreamingCode.raw} />

          <h2 id="next" className="h2">Next steps</h2>
          <div className="card-grid">
            <a className="card" href="flow.html">
              <div className="card-ico"><Icon name="puzzle" size={16}/></div>
              <h3>PRISM <code>answer()</code> flow</h3>
              <p>The 5-step agentic loop. Analyzer → Recall → Selector⇔Adder → Generator(N=7) → Verifier.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="api.html">
              <div className="card-ico"><Icon name="code" size={16}/></div>
              <h3>API reference</h3>
              <p>Every public type, every method signature, every keyword argument.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="audit.html">
              <div className="card-ico"><Icon name="shield" size={16}/></div>
              <h3>Audit & lineage</h3>
              <p>Per-row version chains. Replay any past agent state with one query.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="locomo.html">
              <div className="card-ico"><Icon name="sparkle" size={16}/></div>
              <h3>LoCoMo benchmark</h3>
              <p>60/81 (74.1%) on LoCoMo conv-1 with the v0.3 entity-index PRISM loop.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
          </div>

          <Feedback />
          <PageFoot
            prev={{ label: 'Introduction', href: 'index.html' }}
            next={{ label: 'PRISM flow', href: 'flow.html' }}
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
