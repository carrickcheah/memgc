// Home / Introduction page
function Home() {
  const shell = useShell();
  const tocItems = [
    { id: 'what', label: 'What is MemGC?' },
    { id: 'who', label: 'Who is it for?' },
    { id: 'how', label: 'How it works' },
    { id: 'spearhead', label: 'answer() — the spearhead', level: 3 },
    { id: 'extract', label: 'extract() — atomic writes', level: 3 },
    { id: 'consolidate', label: 'consolidate() — YAML snapshot', level: 3 },
    { id: 'sweep', label: 'sweep() — calibrated decay', level: 3 },
    { id: 'audit-link', label: 'Audit & lineage', level: 3 },
    { id: 'storage', label: 'Storage backends', level: 3 },
    { id: 'different', label: 'What makes it different?' },
    { id: 'start', label: 'Where to start' },
    { id: 'principles', label: 'Design principles' },
  ];

  return (
    <div className="app">
      <Topbar section="docs" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="introduction" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Introduction</span>
          </div>

          <div className="eyebrow">Documentation · v0.3</div>
          <h1 className="h1">Self-hostable AI memory for <em>production agents.</em></h1>
          <p className="lede">
            Your agents remember things. Over time they remember too much, get confused, and cost a fortune.
            MemGC throws away the old stuff intelligently — so your agents stay sharp, fast, and cheap.
            Runs on your own server.
          </p>

          <div style={{display:'flex', gap:10, marginBottom:36, flexWrap:'wrap'}}>
            <a href="quickstart.html" className="btn-primary">
              <Icon name="rocket" size={13} stroke={2}/> Start in 2 minutes
            </a>
            <a href="api.html" className="btn-ghost" style={{border:'1px solid var(--line)'}}>
              <Icon name="code" size={13} stroke={2} style={{marginRight:6}}/> Read the API reference
            </a>
            <span className="tag-pill">
              <span style={{width:6,height:6,borderRadius:'50%',background:'oklch(0.62 0.12 150)'}}/>
              v0.3 live on PyPI
            </span>
          </div>

          <h2 id="what" className="h2">What is MemGC?</h2>
          <p>
            MemGC is a memory layer for AI agents that takes <em>forgetting</em> seriously. Most memory
            systems focus on what to remember — MemGC focuses on what to <strong>throw away</strong>,
            mathematically and predictably, so your agent's context never bloats into hallucination
            territory or runaway token bills.
          </p>
          <p>
            It's a pure Python library, installs with <code>uv add memgc</code>, and runs entirely on
            your own server. Your data never touches our infrastructure — there isn't any. TypeScript
            bindings are on the roadmap; today the library is Python-first.
          </p>

          <h3 style={{marginTop:40, marginBottom:16, fontSize:15, fontWeight:600, color:'var(--ink-2)'}}>The five primitives</h3>
          <figure style={{margin:'0 0 36px', padding:'32px 24px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <div style={{display:'grid', gridTemplateColumns:'1fr 1fr 1fr 1fr 1fr', gap:8, alignItems:'stretch', fontFamily:'var(--font-mono)', fontSize:11.5}}>
              <div style={{padding:'14px 10px', border:'1px solid var(--line)', borderRadius:8, background:'var(--bg)', textAlign:'center'}}>
                <div style={{fontSize:16, marginBottom:4}}>🛠️</div>
                <strong>MemGC.open()</strong>
                <div style={{marginTop:4, color:'var(--ink-3)', fontSize:10.5}}>open a DB</div>
              </div>
              <div style={{padding:'14px 10px', border:'1px solid var(--line)', borderRadius:8, background:'var(--bg)', textAlign:'center'}}>
                <div style={{fontSize:16, marginBottom:4}}>📥</div>
                <strong>extract()</strong>
                <div style={{marginTop:4, color:'var(--ink-3)', fontSize:10.5}}>atomic writes</div>
              </div>
              <div style={{padding:'14px 10px', border:'1px solid var(--line)', borderRadius:8, background:'var(--bg)', textAlign:'center'}}>
                <div style={{fontSize:16, marginBottom:4}}>📜</div>
                <strong>consolidate()</strong>
                <div style={{marginTop:4, color:'var(--ink-3)', fontSize:10.5}}>YAML snapshot</div>
              </div>
              <div style={{padding:'14px 10px', border:'1px solid var(--line)', borderRadius:8, background:'var(--bg)', textAlign:'center'}}>
                <div style={{fontSize:16, marginBottom:4}}>🗑️</div>
                <strong>sweep()</strong>
                <div style={{marginTop:4, color:'var(--ink-3)', fontSize:10.5}}>decay GC</div>
              </div>
              <div style={{padding:'14px 10px', border:'1px solid var(--accent)', borderRadius:8, background:'var(--accent-soft)', color:'var(--accent-ink)', textAlign:'center'}}>
                <div style={{fontSize:16, marginBottom:4}}>🎯</div>
                <strong>answer()</strong>
                <div style={{marginTop:4, color:'var(--ink-3)', fontSize:10.5}}>search + synth</div>
              </div>
            </div>
            <figcaption style={{textAlign:'center', marginTop:20, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)'}}>
              One method per category. <code>answer()</code> is the spearhead — it runs the full PRISM loop and returns synthesized text plus the supporting evidence.
            </figcaption>
          </figure>

          <h2 id="who" className="h2">Who is it for?</h2>
          <p>
            Engineering teams running AI agents in production. Anyone whose agent's context window
            keeps growing, whose token bill keeps climbing, or whose compliance review asks the
            question "show me what your agent knew on Tuesday at 3pm." If you've ever been told
            <em style={{color:'var(--ink-3)', fontStyle:'italic'}}> "just summarize the history"</em> and
            felt that's not a real answer — MemGC is for you.
          </p>

          <h2 id="how" className="h2">How it works</h2>
          <p>
            Five primitives. Each one is the single public method in its category — no{' '}
            <code>_basic</code>/<code>_advanced</code> variants, no "pick the right one" branching.
            Every tuning knob, every prompt iteration, every benchmark goes into the one method.
          </p>

          <h3 id="spearhead" className="h3">answer() — the agentic spearhead</h3>
          <p>
            <code>mc.answer(question)</code> returns an <code>Answer</code> dataclass carrying the
            synthesized text plus the supporting evidence. Underneath it runs the full PRISM loop:
            Analyzer (1 LLM) → entity-filtered recall (vec + BM25 + cross-encoder reranker, no LLM) →
            Selector ⇔ Adder (2-4 LLMs) → Generator with N=7 self-consistency (7 LLMs in parallel) →
            Verifier (0-1 LLM). <strong>10-13 LLM calls per question.</strong>{' '}
            <a className="inline" href="flow.html">See the full flow →</a>
          </p>

          <h3 id="extract" className="h3">extract() — atomic memory writes</h3>
          <p>
            <code>mc.extract(messages)</code> turns a conversation into atomic <code>Memory</code> rows.
            Every row carries an SHA-1 content hash for verbatim dedup, plus the v0.3 entity tags
            (spaCy-style regex extractor) that drive the entity-filter pre-narrow in{' '}
            <code>answer()</code>. The entity index turns retrieval from "search the whole DB" into
            "search the rows tagged with Maria first".
          </p>

          <h3 id="consolidate" className="h3">consolidate() — YAML snapshot</h3>
          <p>
            <code>mc.consolidate(messages)</code> compresses a noisy conversation into a dense YAML
            <em> AgentState</em> snapshot — learned rules, active task, rolling context. The YAML
            <em> is</em> the contract; no dataclass shape to fight. About 4× compression on real agent
            transcripts. Used when you want to seed the system prompt of the next turn rather than
            stuff the raw history in.
          </p>

          <h3 id="sweep" className="h3">sweep() — calibrated decay</h3>
          <p>
            Every memory has a weighted decay score with four components:{' '}
            <strong>frequency</strong> (recall count), <strong>recency</strong> (half-life decay),{' '}
            <strong>consolidation</strong> (lineage version — system-revisit signal), and{' '}
            <strong>conceptual</strong> (tag/entity coverage). Weights sum to 1.0 by default; rows
            whose weighted score falls below the survival threshold get archived on the next sweep
            call. <code>dry_run=True</code> previews the decision without writing. Math decides what
            stays — not an LLM judge.
          </p>

          <h3 id="audit-link" className="h3">Audit & lineage</h3>
          <p>
            Every <code>Memory</code> row carries a <code>(status, version, lineage_id)</code> triple.
            Updates produce a new row with <code>version + 1</code>; the prior row flips to{' '}
            <code>archived</code> rather than being destroyed. The full chain stays readable, so
            "what did the agent know about X at any point in the past" is one query.{' '}
            <a className="inline" href="audit.html">Read more →</a>
          </p>

          <h3 id="storage" className="h3">Storage backends</h3>
          <p>
            One backend ships today. Two more are on the roadmap, behind the same{' '}
            <code>Storage</code> interface:
          </p>
          <ul>
            <li>
              <strong>Tier 1 (ships today) — sqlite-vec + FTS5.</strong> Suitable up to ~500K
              memories on a single machine. The default when you call{' '}
              <code>MemGC.open(path)</code>. Brute-force KNN, sub-second at this scale.
            </li>
            <li>
              <strong>Tier 2 (roadmap, v0.4) — Postgres + pgvector + tsvector BM25.</strong>{' '}
              Suitable for 1M-100M memories, multi-writer, multi-tenant. Auto-migrates with the{' '}
              <code>memgc_</code> table prefix. Adds HNSW for vector queries at scale.
            </li>
            <li>
              <strong>Tier 3 (roadmap, community) — Qdrant / Pinecone / Weaviate.</strong>{' '}
              Externally-hosted vector DBs behind the same pluggable interface.
            </li>
          </ul>

          <h2 id="different" className="h2">What makes it different?</h2>
          <ul>
            <li>
              <strong><code>answer()</code> is agentic, not just retrieval.</strong> Mem0 returns a
              list of memory dicts and expects you to wire your own RAG. MemGC's spearhead runs the
              full PRISM loop and returns synthesized text plus the evidence — one method, one
              call, one stable return type.
            </li>
            <li>
              <strong>Calibrated decay you can tune.</strong> The 4-component score is documented,
              the half-life is documented, the weights are caller-tunable. No LLM-as-judge for "is
              this still relevant" — you get math.
            </li>
            <li>
              <strong>Audit-trail-by-default.</strong> Every row has a version chain.{' '}
              Updates archive the prior row rather than overwrite. Replaying any past state is one
              SELECT.
            </li>
            <li>
              <strong>Entity index built in.</strong> Ported from Mem0's spaCy extractor + co-occurrence
              edge graph, but folded into <code>answer()</code> as a SQL pre-narrow before vec/BM25
              runs. Drops the search universe from "all memories" to typically a few hundred per query.
            </li>
            <li>
              <strong>BYO storage / LLM / embedder / reranker.</strong> Defaults work out of the box
              (sqlite-vec, Azure OpenAI, bge-m3 local, bge-reranker-v2-m3 local). Swap any of them
              via the corresponding <code>Storage</code> / <code>LlmClient</code> /{' '}
              <code>Embedder</code> / <code>Reranker</code> Protocol.
            </li>
            <li>
              <strong>LoCoMo conv-1: 60/81 (74.1%) overall</strong> with the v0.3 entity-index PRISM
              loop — 8/11 multi-hop, 22/26 temporal, 30/44 single-hop.{' '}
              <a className="inline" href="locomo.html">See the methodology →</a>
            </li>
          </ul>

          <h2 id="start" className="h2">Where to start</h2>
          <p>Pick the path that matches how you learn.</p>

          <div className="card-grid">
            <a className="card" href="quickstart.html">
              <div className="card-ico"><Icon name="rocket" size={16}/></div>
              <h3>Quickstart</h3>
              <p><code>uv add memgc</code>, open a handle, extract your first memory, call <code>answer()</code>. ~5 minutes.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="flow.html">
              <div className="card-ico"><Icon name="puzzle" size={16}/></div>
              <h3>PRISM <code>answer()</code> flow</h3>
              <p>The 5-step agentic loop behind <code>mc.answer()</code>. 10-13 LLM calls, step by step.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="api.html">
              <div className="card-ico"><Icon name="code" size={16}/></div>
              <h3>API reference</h3>
              <p>The <code>MemGC</code> handle, the <code>Memory</code> and <code>Answer</code> dataclasses, the four pluggable Protocols.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="locomo.html">
              <div className="card-ico"><Icon name="sparkle" size={16}/></div>
              <h3>LoCoMo conv-1: 74.1%</h3>
              <p>The benchmark numbers, what was tuned, what was measured, full reproduction recipe.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="audit.html">
              <div className="card-ico"><Icon name="shield" size={16}/></div>
              <h3>Audit & lineage</h3>
              <p>Per-row version chains. SOC 2 / GDPR / forensic-ready, on by default.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
            <a className="card" href="https://github.com/carrickcheah/memgc" target="_blank" rel="noreferrer">
              <div className="card-ico"><Icon name="ext" size={16}/></div>
              <h3>GitHub</h3>
              <p>Read the source, file an issue, send a PR. Apache 2.0.</p>
              <span className="arr"><Icon name="arrowR" size={14} stroke={2}/></span>
            </a>
          </div>

          <h2 id="principles" className="h2">Design principles</h2>
          <p>
            Three ideas shape every product decision. When something in the API feels unusual,
            <em style={{color:'var(--ink-3)', fontStyle:'italic'}}> "why did they do it like that?"</em> — these are the answer.
          </p>

          <h3 className="h3">One method per category</h3>
          <p>
            Five public primitives. No <code>extract_basic</code> / <code>extract_advanced</code>{' '}
            siblings, no <code>retrieve()</code> + <code>retrieve_with_rerank()</code> options. Every
            tuning knob, every prompt iteration, every regression test goes into the one method. The
            library is a sharpened weapon, not a toolbox. <code>answer()</code> always runs the full
            PRISM loop; if a question is simple, the loop costs ~80s — that's the price of being
            best-in-world for the category.
          </p>

          <h3 className="h3">Math, not vibes</h3>
          <p>
            Forgetting is a math problem, not a judgment problem. <code>sweep()</code> computes a
            deterministic 4-component weighted score and archives whatever falls below threshold. No
            LLM judge says "is this still relevant" — judges hallucinate, drift, and cost money. A
            documented formula doesn't.
          </p>

          <Callout type="note" title="Why this matters">
            Auditors, regulators, and your own future debugging self will thank you for a
            forgetting policy that runs identically every time. <code>(weights, half_life)</code>{' '}
            in, archived set out.
          </Callout>

          <h3 className="h3">Stateless by construction</h3>
          <p>
            MemGC stores nothing of its own. Your data lives in <em>your</em> SQLite file (Tier 1)
            or <em>your</em> Postgres database (Tier 2, roadmap). MemGC manages the tables inside
            it and never touches the rest. Drop the database, the entire MemGC state is gone —
            there's no separate cache, no daemon, no remote endpoint phoning home.
          </p>

          <Feedback />
          <PageFoot next={{ label: 'Quickstart', href: 'quickstart.html' }} />
        </article>
        <TOC items={tocItems} />
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<Home />);
