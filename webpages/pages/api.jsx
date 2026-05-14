// API reference page
function Api() {
  const shell = useShell();
  const tocItems = [
    { id: 'overview', label: 'Overview' },
    { id: 'memgc', label: 'MemGC handle' },
    { id: 'memgc-open', label: 'MemGC.open()', level: 3 },
    { id: 'memgc-close', label: 'close() / context manager', level: 3 },
    { id: 'memgc-extract', label: 'extract()', level: 3 },
    { id: 'memgc-consolidate', label: 'consolidate()', level: 3 },
    { id: 'memgc-dreaming', label: 'dreaming()', level: 3 },
    { id: 'memgc-answer', label: 'answer()', level: 3 },
    { id: 'answer', label: 'Answer' },
    { id: 'memory', label: 'Memory' },
    { id: 'dreamstats', label: 'DreamStats' },
    { id: 'protocols', label: 'Pluggable Protocols' },
  ];

  const memoryShape = {
    code: `<span style="color:oklch(0.50 0.14 250)">from</span> pydantic <span style="color:oklch(0.50 0.14 250)">import</span> BaseModel, Field
<span style="color:oklch(0.50 0.14 250)">from</span> typing <span style="color:oklch(0.50 0.14 250)">import</span> Literal

Status = Literal[<span style="color:oklch(0.55 0.14 30)">"active"</span>, <span style="color:oklch(0.55 0.14 30)">"archived"</span>]

<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>Memory</strong></span>(BaseModel):
    id:                <span style="color:#1B1714">str</span>                          <span style="color:#7A6E63"># uuid4 hex</span>
    text:              <span style="color:#1B1714">str</span>
    speaker:           <span style="color:#1B1714">str</span> | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>
    date:              <span style="color:#1B1714">str</span> | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>          <span style="color:#7A6E63"># ISO date, the *speaker's* time</span>
    created_at:        <span style="color:#1B1714">str</span>                          <span style="color:#7A6E63"># ISO datetime, server clock</span>
    hash:              <span style="color:#1B1714">str</span> = <span style="color:oklch(0.55 0.14 30)">""</span>                     <span style="color:#7A6E63"># SHA-1 of text — verbatim dedup</span>
    status:            Status = <span style="color:oklch(0.55 0.14 30)">"active"</span>
    version:           <span style="color:#1B1714">int</span> = <span style="color:#7A6E63">1</span>
    lineage_id:        <span style="color:#1B1714">str</span> = <span style="color:oklch(0.55 0.14 30)">""</span>                     <span style="color:#7A6E63"># shared across every version</span>
    recall_count:      <span style="color:#1B1714">int</span> = <span style="color:#7A6E63">0</span>
    last_recalled_at:  <span style="color:#1B1714">str</span> | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>
    embedding:         <span style="color:#1B1714">list</span>[<span style="color:#1B1714">float</span>] | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>`,
    raw: `from pydantic import BaseModel, Field
from typing import Literal

Status = Literal["active", "archived"]

class Memory(BaseModel):
    id:                str                          # uuid4 hex
    text:              str
    speaker:           str | None = None
    date:              str | None = None            # ISO date, the *speaker's* time
    created_at:        str                          # ISO datetime, server clock
    hash:              str = ""                     # SHA-1 of text — verbatim dedup
    status:            Status = "active"
    version:           int = 1
    lineage_id:        str = ""                     # shared across every version
    recall_count:      int = 0
    last_recalled_at:  str | None = None
    embedding:         list[float] | None = None`,
  };

  const answerShape = {
    code: `<span style="color:oklch(0.50 0.14 250)">from</span> dataclasses <span style="color:oklch(0.50 0.14 250)">import</span> dataclass, field

<span style="color:oklch(0.50 0.14 250)">@dataclass</span>(frozen=<span style="color:#1B1714">True</span>)
<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>Answer</strong></span>:
    text:      <span style="color:#1B1714">str</span>                              <span style="color:#7A6E63"># synthesized answer; str(answer) returns this</span>
    memories:  <span style="color:#1B1714">list</span>[Memory]                      <span style="color:#7A6E63"># supporting evidence (5-25 rows)</span>
    elapsed_s: <span style="color:#1B1714">float</span>                            <span style="color:#7A6E63"># wall-clock seconds</span>
    tokens:    <span style="color:#1B1714">dict</span>[<span style="color:#1B1714">str</span>, <span style="color:#1B1714">int</span>]                  <span style="color:#7A6E63"># {"input": ..., "output": ...}</span>

    <span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714">__str__</span>(self) -&gt; <span style="color:#1B1714">str</span>:
        <span style="color:oklch(0.50 0.14 250)">return</span> self.text`,
    raw: `from dataclasses import dataclass, field

@dataclass(frozen=True)
class Answer:
    text:      str                              # synthesized answer; str(answer) returns this
    memories:  list[Memory]                      # supporting evidence (5-25 rows)
    elapsed_s: float                            # wall-clock seconds
    tokens:    dict[str, int]                  # {"input": ..., "output": ...}

    def __str__(self) -> str:
        return self.text`,
  };

  const dreamStatsShape = {
    code: `<span style="color:oklch(0.50 0.14 250)">@dataclass</span>(frozen=<span style="color:#1B1714">True</span>)
<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>DreamStats</strong></span>:
    scanned:        <span style="color:#1B1714">int</span>          <span style="color:#7A6E63"># active rows examined</span>
    archived:       <span style="color:#1B1714">int</span>          <span style="color:#7A6E63"># rows whose status flipped to 'archived'</span>
    kept:           <span style="color:#1B1714">int</span>          <span style="color:#7A6E63"># scanned - archived</span>
    elapsed_s:      <span style="color:#1B1714">float</span>
    threshold:      <span style="color:#1B1714">float</span>        <span style="color:#7A6E63"># echoed back for log clarity</span>
    half_life_days: <span style="color:#1B1714">float</span>
    archived_ids:   <span style="color:#1B1714">list</span>[<span style="color:#1B1714">str</span>] = []
    dry_run:        <span style="color:#1B1714">bool</span> = <span style="color:#1B1714">False</span>

    <span style="color:#7A6E63"># __str__ prints a one-line summary suitable for logging</span>`,
    raw: `@dataclass(frozen=True)
class DreamStats:
    scanned:        int          # active rows examined
    archived:       int          # rows whose status flipped to 'archived'
    kept:           int          # scanned - archived
    elapsed_s:      float
    threshold:      float        # echoed back for log clarity
    half_life_days: float
    archived_ids:   list[str] = []
    dry_run:        bool = False

    # __str__ prints a one-line summary suitable for logging`,
  };

  const protocolsCode = {
    code: `<span style="color:#7A6E63"># Storage — the persistence layer (Tier 1 ships sqlite-vec + FTS5).</span>
<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>Storage</strong></span>:
    <span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714">__init__</span>(self, db_path: <span style="color:#1B1714">str</span> | Path) -&gt; <span style="color:#1B1714">None</span>: ...
    <span style="color:#7A6E63"># save / search_by_embedding / search_by_text / archive / history / dreaming / close ...</span>

<span style="color:#7A6E63"># LlmClient — chat-completion Protocol. AzureOpenAIClient ships in-tree.</span>
<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>LlmClient</strong></span>(Protocol):
    <span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714">chat</span>(self, messages: <span style="color:#1B1714">list</span>[ChatMessage], **kw) -&gt; ChatResponse: ...

<span style="color:#7A6E63"># Embedder — turns text into vectors. BgeEmbedder (bge-m3, 1024-d) is the default.</span>
<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>Embedder</strong></span>(Protocol):
    <span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714">embed</span>(self, texts: <span style="color:#1B1714">list</span>[<span style="color:#1B1714">str</span>]) -&gt; <span style="color:#1B1714">list</span>[<span style="color:#1B1714">list</span>[<span style="color:#1B1714">float</span>]]: ...

<span style="color:#7A6E63"># Reranker — cross-encoder by default (bge-reranker-v2-m3).</span>
<span style="color:oklch(0.50 0.14 250)">class</span> <span style="color:#1B1714"><strong>Reranker</strong></span>(Protocol):
    <span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714">rerank</span>(self, query: <span style="color:#1B1714">str</span>, docs: <span style="color:#1B1714">list</span>[<span style="color:#1B1714">str</span>]) -&gt; <span style="color:#1B1714">list</span>[<span style="color:#1B1714">float</span>]: ...`,
    raw: `# Storage — the persistence layer (Tier 1 ships sqlite-vec + FTS5).
class Storage:
    def __init__(self, db_path: str | Path) -> None: ...
    # save / search_by_embedding / search_by_text / archive / history / dreaming / close ...

# LlmClient — chat-completion Protocol. AzureOpenAIClient ships in-tree.
class LlmClient(Protocol):
    def chat(self, messages: list[ChatMessage], **kw) -> ChatResponse: ...

# Embedder — turns text into vectors. BgeEmbedder (bge-m3, 1024-d) is the default.
class Embedder(Protocol):
    def embed(self, texts: list[str]) -> list[list[float]]: ...

# Reranker — cross-encoder by default (bge-reranker-v2-m3).
class Reranker(Protocol):
    def rerank(self, query: str, docs: list[str]) -> list[float]: ...`,
  };

  const openSig = {
    code: `<span style="color:oklch(0.50 0.14 250)">@classmethod</span>
<span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714"><strong>open</strong></span>(
    cls,
    path:     <span style="color:#1B1714">str</span> | Path,
    embedder: Embedder  | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>,
    llm:      LlmClient | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>,
    reranker: Reranker  | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>,
) -&gt; MemGC: ...`,
    raw: `@classmethod
def open(
    cls,
    path:     str | Path,
    embedder: Embedder  | None = None,
    llm:      LlmClient | None = None,
    reranker: Reranker  | None = None,
) -> MemGC: ...`,
  };

  const answerSig = {
    code: `<span style="color:oklch(0.50 0.14 250)">def</span> <span style="color:#1B1714"><strong>answer</strong></span>(
    self,
    question:       <span style="color:#1B1714">str</span>,
    *,
    k_pool:         <span style="color:#1B1714">int</span> = <span style="color:#7A6E63">100</span>,
    n_iterations:   <span style="color:#1B1714">int</span> = <span style="color:#7A6E63">3</span>,
    n_samples:      <span style="color:#1B1714">int</span> = <span style="color:#7A6E63">7</span>,
    use_reranker:   <span style="color:#1B1714">bool</span> = <span style="color:#1B1714">True</span>,
    verbose:        <span style="color:#1B1714">bool</span> = <span style="color:#1B1714">False</span>,
    trace_path:     <span style="color:#1B1714">str</span> | Path | <span style="color:#1B1714">None</span> = <span style="color:#1B1714">None</span>,
) -&gt; Answer: ...`,
    raw: `def answer(
    self,
    question:       str,
    *,
    k_pool:         int = 100,
    n_iterations:   int = 3,
    n_samples:      int = 7,
    use_reranker:   bool = True,
    verbose:        bool = False,
    trace_path:     str | Path | None = None,
) -> Answer: ...`,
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

          <div className="eyebrow">API · v0.3</div>
          <h1 className="h1">API Reference.</h1>
          <p className="lede">
            The complete public surface of <code>memgc</code>. Five primitive methods on the{' '}
            <code>MemGC</code> handle plus lifecycle helpers, two return-value dataclasses
            (<code>Answer</code>, <code>DreamStats</code>) and the persisted <code>Memory</code>
            row, plus four pluggable Protocols (<code>Storage</code>, <code>LlmClient</code>,{' '}
            <code>Embedder</code>, <code>Reranker</code>).
          </p>

          <Callout type="info" title="Python today, TypeScript later">
            v0.3 is pure Python. <code>uv add memgc</code> is the only install path. TypeScript
            bindings (driving the same SQLite file from a Node/Bun runtime) are on the roadmap;
            today the Python surface is the only surface.
          </Callout>

          <h2 id="overview" className="h2">Overview</h2>
          <p>The library exposes exactly one public method per category — no variants, no choices.</p>
          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Category</th>
                  <th style={{padding:'10px 14px'}}>Method</th>
                  <th style={{padding:'10px 14px'}}>Returns</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13, fontFamily:'var(--font-mono)'}}>
                {[
                  ['Construct',           'MemGC.open(path)',          'MemGC'],
                  ['Write atomic facts',  'mc.extract(messages)',      'list[str]   # ids'],
                  ['Compress',            'mc.consolidate(messages)',  'str         # YAML'],
                  ['Forget',              'mc.dreaming(...)',             'DreamStats'],
                  ['Search + synthesise', 'mc.answer(question)',       'Answer'],
                ].map(([cat, sig, ret]) => (
                  <tr key={cat} style={{borderBottom:'1px solid var(--line)'}}>
                    <td style={{padding:'10px 14px 10px 0', fontFamily:'var(--font-sans)', color:'var(--ink-2)'}}>{cat}</td>
                    <td style={{padding:'10px 14px'}}>{sig}</td>
                    <td style={{padding:'10px 14px', color:'var(--ink-3)'}}>{ret}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:14, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              Plus lifecycle scaffolding: <code>mc.close()</code> and context-manager support (<code>with MemGC.open(p) as mc:</code>).
            </figcaption>
          </figure>

          <p>
            Retrieval is internal — <code>mc._recall()</code> is the private hybrid primitive used by{' '}
            <code>answer()</code> under the hood. Public consumers always go through{' '}
            <code>answer()</code> and read <code>answer.memories</code> for the evidence.
          </p>

          <h2 id="memgc" className="h2">MemGC handle</h2>
          <p>
            The entry point. Wraps a <code>Storage</code> plus lazy-loaded <code>Embedder</code> /{' '}
            <code>LlmClient</code> / <code>Reranker</code>. Every method is synchronous —{' '}
            no <code>async</code>/<code>await</code>.
          </p>

          <h3 id="memgc-open" className="h3">MemGC.open(path, …) → MemGC</h3>
          <p>
            Open or create a memgc database at <code>path</code>. Auto-creates the SQLite schema and
            v0.3 entity tables (<code>entity</code>, <code>memory_entity</code>,{' '}
            <code>entity_edge</code>) on first use. Defaults that lazy-load on first call:
          </p>
          <ul>
            <li><strong>Embedder</strong> — <code>BgeEmbedder</code> (local <code>bge-m3</code>, 1024-d, MPS on Apple silicon).</li>
            <li><strong>LLM</strong> — <code>AzureOpenAIClient.from_env()</code> reading from the repo-root <code>.env</code>.</li>
            <li><strong>Reranker</strong> — <code>CrossEncoderReranker</code> (<code>bge-reranker-v2-m3</code>, ~2.3 GB, cached to <code>~/.cache/huggingface</code>).</li>
          </ul>
          <p>Pass <code>embedder</code>, <code>llm</code>, or <code>reranker</code> explicitly to inject custom backends.</p>
          <CodeBlock filename="MemGC.open" code={openSig.code} raw={openSig.raw} />

          <h3 id="memgc-close" className="h3">close() / context manager</h3>
          <p>
            <code>mc.close()</code> closes the underlying SQLite connection. <code>MemGC</code> also
            implements <code>__enter__</code> / <code>__exit__</code> so it can be used as a context
            manager:
          </p>
          <CodeBlock
            filename="context manager"
            code={`<span style="color:oklch(0.50 0.14 250)">with</span> MemGC.open(<span style="color:oklch(0.55 0.14 30)">"agent.db"</span>) <span style="color:oklch(0.50 0.14 250)">as</span> mc:
    ans = mc.answer(<span style="color:oklch(0.55 0.14 30)">"what did Alice mention about ballet?"</span>)
    <span style="color:oklch(0.50 0.14 250)">print</span>(ans)`}
            raw={`with MemGC.open("agent.db") as mc:
    ans = mc.answer("what did Alice mention about ballet?")
    print(ans)`}
          />

          <h3 id="memgc-extract" className="h3">extract(messages, session_date=None) → list[str]</h3>
          <p>
            Distill a transcript into atomic <code>Memory</code> rows and persist them. Returns the
            ids of the new rows (empty list if nothing was durable). Verbatim duplicates are deduped
            by SHA-1 content hash; entity tags are computed via the regex extractor and stored in{' '}
            <code>memory_entity</code> for later entity-filtered recall.
          </p>
          <CodeBlock
            filename="extract — input shape"
            code={`ids = mc.extract([
    {<span style="color:oklch(0.55 0.14 30)">"role"</span>: <span style="color:oklch(0.55 0.14 30)">"user"</span>, <span style="color:oklch(0.55 0.14 30)">"content"</span>: <span style="color:oklch(0.55 0.14 30)">"I moved to Brooklyn last June for the dance scene."</span>},
])
<span style="color:#7A6E63"># → ['8b1c…', '9f02…']  (one row per atomic fact)</span>`}
            raw={`ids = mc.extract([
    {"role": "user", "content": "I moved to Brooklyn last June for the dance scene."},
])
# → ['8b1c…', '9f02…']  (one row per atomic fact)`}
          />

          <h3 id="memgc-consolidate" className="h3">consolidate(messages) → str</h3>
          <p>
            Compresses a conversation into a dense YAML AgentState snapshot — <code>id</code>,{' '}
            <code>learned_rules</code>, <code>active_task</code>, <code>context_history</code>. The
            YAML <em>is</em> the contract; the return type is a plain <code>str</code>. Typical
            compression on real agent transcripts: ~4×.
          </p>

          <h3 id="memgc-dreaming" className="h3">dreaming(threshold, half_life_days, *, weights=None, dry_run=False) → DreamStats</h3>
          <p>
            Score every active row with the 4-component weighted decay formula and archive rows
            below the threshold. The four components:
          </p>
          <ul>
            <li><strong>frequency</strong> — recall count, normalized</li>
            <li><strong>recency</strong> — true half-life decay against <code>created_at</code></li>
            <li><strong>consolidation</strong> — lineage <code>version</code> (system-revisit signal)</li>
            <li><strong>conceptual</strong> — entity / tag coverage</li>
          </ul>
          <p>
            Default weights sum to 1.0 (<code>frequency=0.40</code>, plus three more summing to 0.60).
            Override via <code>weights=ScoreWeights(...)</code>; the helper validates that the four
            still sum to 1.0. <code>dry_run=True</code> returns the same{' '}
            <code>DreamStats</code> without writing — useful for tuning the threshold against your
            corpus before turning loose on a real DB.
          </p>

          <h3 id="memgc-answer" className="h3">answer(question, *, k_pool, n_iterations, n_samples, …) → Answer</h3>
          <p>
            The spearhead. Always runs the full PRISM loop. Returns an <code>Answer</code>{' '}
            dataclass:
          </p>
          <ul>
            <li><code>answer.text</code> — synthesized answer string</li>
            <li><code>answer.memories</code> — the 5-25 supporting memories</li>
            <li><code>answer.elapsed_s</code> — wall-clock seconds</li>
            <li><code>answer.tokens</code> — <code>{`{"input": int, "output": int}`}</code> totals</li>
          </ul>
          <p>
            <code>str(answer)</code> and <code>f"{`{answer}`}"</code> return <code>answer.text</code>{' '}
            directly. See <a className="inline" href="flow.html">the PRISM flow page</a> for what
            happens between input and output.
          </p>
          <CodeBlock filename="MemGC.answer" code={answerSig.code} raw={answerSig.raw} />
          <Callout type="note" title="No 'fast path' for answer()">
            There is no mode switch. <code>answer()</code> always runs the full Analyzer → Recall →
            Selector⇔Adder → Generator(N=7) → Verifier loop. If a question is simple, the loop
            costs roughly the same as a complex one — that's the price of being best-in-world for
            the category. If you need a cheaper variant, drop down to <code>_recall()</code>
            directly.
          </Callout>

          <h2 id="answer" className="h2">Answer</h2>
          <p>The return value of <code>mc.answer()</code>. Frozen dataclass, never persisted.</p>
          <CodeBlock filename="memgc.schema.Answer" code={answerShape.code} raw={answerShape.raw} />

          <h2 id="memory" className="h2">Memory</h2>
          <p>
            The persisted row type. Stored in SQLite (table <code>memory</code>), the embedding in{' '}
            <code>vec_memory</code> via <code>sqlite-vec</code>, the searchable text in{' '}
            <code>fts_memory</code> (FTS5), and the entity tags in <code>memory_entity</code>.
          </p>
          <CodeBlock filename="memgc.schema.Memory" code={memoryShape.code} raw={memoryShape.raw} />
          <p>
            <code>status</code> + <code>version</code> + <code>lineage_id</code> together form the
            audit chain — see <a className="inline" href="audit.html">Audit & lineage</a>.{' '}
            <code>hash</code> is SHA-1 hex of <code>text</code> and powers verbatim dedup at
            insert time. <code>recall_count</code> and <code>last_recalled_at</code> feed the
            dreaming frequency component.
          </p>

          <h2 id="dreamstats" className="h2">DreamStats</h2>
          <p>The return value of <code>mc.dreaming()</code>. Frozen dataclass.</p>
          <CodeBlock filename="memgc.schema.DreamStats" code={dreamStatsShape.code} raw={dreamStatsShape.raw} />

          <h2 id="protocols" className="h2">Pluggable Protocols</h2>
          <p>
            Four backends, each behind a Python <code>Protocol</code>. Defaults work out of the box;
            inject your own when you need to.
          </p>
          <CodeBlock filename="memgc.{storage,llm,embedding,rerank}" code={protocolsCode.code} raw={protocolsCode.raw} />
          <ul>
            <li><strong>Storage</strong> — Tier 1: sqlite-vec + FTS5 (ships today, ~500K memories). Tier 2: Postgres + pgvector + tsvector (roadmap, v0.4). Tier 3: Qdrant / Pinecone / Weaviate (roadmap, community).</li>
            <li><strong>LlmClient</strong> — <code>AzureOpenAIClient</code> ships in-tree; BYO any chat-completion-shaped backend.</li>
            <li><strong>Embedder</strong> — <code>BgeEmbedder</code> (default, local 1024-d) and <code>OpenAIEmbedder</code> (Azure text-embedding-3-large, 3072-d, requires re-ingest if you switch).</li>
            <li><strong>Reranker</strong> — <code>CrossEncoderReranker</code> (default, local) and <code>LlmReranker</code> (fallback when sentence-transformers isn't installed).</li>
          </ul>

          <Feedback />
          <PageFoot
            prev={{ label: 'PRISM flow', href: 'flow.html' }}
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
