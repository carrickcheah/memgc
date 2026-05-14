// Home / Introduction page
function Home() {
  const shell = useShell();
  const tocItems = [
    { id: 'capabilities', label: 'Capabilities' },
    { id: 'scale', label: 'Scale' },
    { id: 'accuracy', label: 'Accuracy' },
    { id: 'privacy', label: 'Privacy by design' },
    { id: 'how', label: 'How it works' },
    { id: 'spearhead', label: 'answer() — the spearhead', level: 3 },
    { id: 'extract', label: 'extract() — atomic writes', level: 3 },
    { id: 'consolidate', label: 'consolidate() — YAML snapshot', level: 3 },
    { id: 'sweep', label: 'sweep() — calibrated decay', level: 3 },
    { id: 'audit-link', label: 'Audit & lineage', level: 3 },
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
          <h1 className="h1">Self-hostable AI memory that stays accurate <em>at scale.</em></h1>
          <p className="lede">
            <strong>Bring your own database.</strong> MemGC retrieves the right memories
            from your data — designed to stay accurate at 10 million rows on the Tier 2
            Postgres backend. <strong>Your data never leaves your server.</strong> No
            cloud, no daemon, no telemetry.
          </p>

          <div style={{display:'flex', gap:10, marginBottom:36, flexWrap:'wrap'}}>
            <a href="quickstart.html" className="btn-primary">
              <Icon name="rocket" size={13} stroke={2}/> Start in 2 minutes
            </a>
            <a href="locomo.html" className="btn-ghost" style={{border:'1px solid var(--line)'}}>
              <Icon name="sparkle" size={13} stroke={2} style={{marginRight:6}}/> See the benchmark
            </a>
            <span className="tag-pill">
              <span style={{width:6,height:6,borderRadius:'50%',background:'oklch(0.62 0.12 150)'}}/>
              v0.3 live on PyPI
            </span>
          </div>

          <h2 id="capabilities" className="h2">Capabilities</h2>
          <p>
            Everything MemGC does, at a glance. Each capability has a dedicated page or
            section linked from here.
          </p>
          <div style={{display:'grid', gridTemplateColumns:'repeat(auto-fit, minmax(260px, 1fr))', gap:14, margin:'20px 0 32px'}}>
            {[
              {ico:'database', title:'Bring your own database',     body:'sqlite-vec + FTS5 ships today. Postgres + pgvector + HNSW (v0.4 roadmap) and Qdrant / Pinecone / Weaviate (community) plug in behind the same Storage Protocol — same answer() API, swap the backend without code changes.'},
              {ico:'sparkle',  title:'Accurate at scale',           body:'PRISM agentic answer() loop with v0.3 entity-index pre-narrowing. 74.1% on LoCoMo conv-1 end-to-end QA — ahead of Mem0 / MemMachine / Backboard on the same dataset. Designed to stay accurate at 10M+ rows on Tier 2.'},
              {ico:'shield',   title:'Privacy by design',           body:'Pure Python library. Runs in your process. Reads and writes only the database you point it at. No daemon, no SaaS, no telemetry, no egress. Your data stays with your storage.'},
              {ico:'puzzle',   title:'Agentic retrieval (PRISM)',   body:'mc.answer(question) runs Analyzer → entity-filtered Recall → Selector⇔Adder → Generator (N=7 self-consistency) → Verifier. Returns synthesized text plus the evidence that justifies it.'},
              {ico:'cpu',      title:'Entity-filtered recall',      body:'v0.3 spaCy-style regex extractor tags entities on every Memory row. answer() narrows the candidate pool by entity-id JOIN before vec/BM25 fusion — drops the search universe from millions to hundreds.'},
              {ico:'list',     title:'Audit-trail by default',      body:'Every Memory row carries (status, version, lineage_id). Updates archive the prior row instead of overwriting. Replay any past agent state with one SELECT.'},
              {ico:'zap',      title:'Calibrated decay (sweep)',    body:'Math-driven garbage collection. 4-component weighted score (frequency / recency / consolidation / conceptual) decides what to archive. Same weights → same decision every time. No LLM-as-judge.'},
              {ico:'code',     title:'YAML AgentState snapshot',    body:'mc.consolidate(messages) compresses a noisy log into a dense YAML AgentState — learned rules, active task, rolling context. ~4× compression on real transcripts.'},
              {ico:'puzzle',   title:'BYO LLM / embedder / reranker', body:'Defaults work out of the box (Azure OpenAI, bge-m3 local, bge-reranker-v2-m3 local). Swap any of them via Python Protocols — no per-vendor glue in core.'},
            ].map((cap) => (
              <div key={cap.title} style={{padding:'18px 18px', border:'1px solid var(--line)', borderRadius:10, background:'var(--bg-elev)'}}>
                <div style={{display:'flex', alignItems:'center', gap:8, marginBottom:8}}>
                  <span style={{display:'inline-flex', width:24, height:24, alignItems:'center', justifyContent:'center', borderRadius:6, background:'var(--accent-soft)', color:'var(--accent-ink)'}}>
                    <Icon name={cap.ico} size={14} />
                  </span>
                  <strong style={{fontSize:14}}>{cap.title}</strong>
                </div>
                <div style={{fontSize:13, color:'var(--ink-2)', lineHeight:1.55}}>{cap.body}</div>
              </div>
            ))}
          </div>

          <h2 id="scale" className="h2">Scale</h2>
          <p>
            Three storage tiers behind one <code>Storage</code> Protocol. The{' '}
            <code>answer()</code> API is identical across all three — storage is the only
            thing that swaps.
          </p>
          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Tier</th>
                  <th style={{padding:'10px 14px'}}>Backend</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>Memories</th>
                  <th style={{padding:'10px 14px'}}>Status</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13, fontFamily:'var(--font-mono)'}}>
                {[
                  ['Tier 1', 'sqlite-vec + FTS5',                  '~500K',  'ships today',     true],
                  ['Tier 2', 'Postgres + pgvector + HNSW',         '10M+',   'v0.4 roadmap',    false],
                  ['Tier 3', 'Qdrant / Pinecone / Weaviate',       '100M+',  'community',       false],
                ].map(([tier, backend, mem, status, hl]) => (
                  <tr key={tier} style={{borderBottom:'1px solid var(--line)', background: hl ? 'var(--accent-soft)' : 'transparent'}}>
                    <td style={{padding:'10px 14px 10px 0', fontWeight: hl ? 700 : 600, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{tier}</td>
                    <td style={{padding:'10px 14px'}}>{backend}</td>
                    <td style={{padding:'10px 14px', textAlign:'right', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{mem}</td>
                    <td style={{padding:'10px 14px', color: hl ? 'var(--accent-ink)' : 'var(--ink-3)', fontFamily:'var(--font-sans)', fontSize:12.5}}>{status}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:14, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              You bring the database. MemGC manages the tables inside it (table prefix <code>memgc_</code> at Tier 2) and never touches the rest.
            </figcaption>
          </figure>

          <h2 id="accuracy" className="h2">Accuracy</h2>
          <p>
            On <strong>LoCoMo conv-1</strong> (the multi-session conversational memory
            benchmark from NeurIPS 2024) MemGC v0.3 scores <strong>60/81 (74.1%)</strong>{' '}
            end-to-end with a lenient judge — ahead of the public numbers for Mem0,
            MemMachine, and Backboard on the same dataset.
          </p>
          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Category</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>n</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>Score</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>%</th>
                </tr>
              </thead>
              <tbody style={{fontFamily:'var(--font-mono)', fontSize:13}}>
                {[
                  ['temporal',   26, '22/26', '84.6%', false],
                  ['multi-hop',  11, '8/11',  '72.7%', false],
                  ['single-hop', 44, '30/44', '68.2%', false],
                  ['overall',    81, '60/81', '74.1%', true],
                ].map(([cat, n, score, pct, hl]) => (
                  <tr key={cat} style={{borderBottom:'1px solid var(--line)', background: hl ? 'var(--accent-soft)' : 'transparent'}}>
                    <td style={{padding:'10px 14px 10px 0', fontWeight: hl ? 700 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{hl && '★ '}{cat}</td>
                    <td style={{padding:'10px 14px', textAlign:'right', color:'var(--ink-3)'}}>{n}</td>
                    <td style={{padding:'10px 14px', textAlign:'right', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{score}</td>
                    <td style={{padding:'10px 14px', textAlign:'right', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{pct}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:14, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              Full methodology, integrity disclosure, and reproduction recipe → <a className="inline" href="locomo.html">locomo.html</a>
            </figcaption>
          </figure>

          <h2 id="privacy" className="h2">Privacy by design</h2>
          <p>
            MemGC is a Python library, not a service. It runs in your process. It reads and
            writes only the database you point it at. There is no daemon, no SaaS endpoint,
            no telemetry beacon, no analytics ping. Drop the database and the entire MemGC
            state is gone — there's no separate cache or remote endpoint to clean up.
          </p>
          <ul>
            <li><strong>Your storage stays yours.</strong> Tier 1 writes to a SQLite file you own. Tier 2 writes to a Postgres database you own. Same for Tier 3.</li>
            <li><strong>Your LLM stays yours.</strong> BYO via the <code>LlmClient</code> Protocol — Azure OpenAI ships in-tree, plug in any other backend.</li>
            <li><strong>Your embeddings stay local by default.</strong> Default embedder is <code>bge-m3</code>, downloaded once and cached at <code>~/.cache/huggingface</code>. No call-outs per query.</li>
            <li><strong>Auditability without exfiltration.</strong> Per-row version chain answers compliance questions without sending data anywhere.</li>
          </ul>

          <h2 id="how" className="h2">How it works</h2>
          <p>
            Five primitives. Each one is the single public method in its category — no{' '}
            <code>_basic</code> / <code>_advanced</code> variants, no "pick the right one"
            branching. Every tuning knob and every regression test goes into the one method.
          </p>
          <h3 style={{marginTop:32, marginBottom:16, fontSize:15, fontWeight:600, color:'var(--ink-2)'}}>The five primitives</h3>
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

          <h3 id="spearhead" className="h3">answer() — the agentic spearhead</h3>
          <p>
            <code>mc.answer(question)</code> returns an <code>Answer</code> dataclass
            carrying the synthesized text plus the supporting evidence. Underneath it runs
            the full PRISM loop: Analyzer (1 LLM) → entity-filtered recall (vec + BM25 +
            cross-encoder reranker, no LLM) → Selector ⇔ Adder (2-4 LLMs) → Generator with
            N=7 self-consistency (7 LLMs in parallel) → Verifier (0-1 LLM).{' '}
            <strong>10-13 LLM calls per question.</strong>{' '}
            <a className="inline" href="flow.html">See the full flow →</a>
          </p>

          <h3 id="extract" className="h3">extract() — atomic memory writes</h3>
          <p>
            <code>mc.extract(messages)</code> turns a conversation into atomic{' '}
            <code>Memory</code> rows. Every row carries an SHA-1 content hash for verbatim
            dedup, plus the v0.3 entity tags (spaCy-style regex extractor) that drive the
            entity-filter pre-narrow in <code>answer()</code>. The entity index turns
            retrieval from "search the whole DB" into "search the rows tagged with Maria
            first" — the trick behind staying accurate at 10M rows.
          </p>

          <h3 id="consolidate" className="h3">consolidate() — YAML snapshot</h3>
          <p>
            <code>mc.consolidate(messages)</code> compresses a noisy conversation into a
            dense YAML <em>AgentState</em> snapshot — learned rules, active task, rolling
            context. The YAML <em>is</em> the contract; no dataclass shape to fight. About
            4× compression on real agent transcripts. Used when you want to seed the system
            prompt of the next turn rather than stuff the raw history in.
          </p>

          <h3 id="sweep" className="h3">sweep() — calibrated decay</h3>
          <p>
            Every memory has a weighted decay score with four components:{' '}
            <strong>frequency</strong> (recall count), <strong>recency</strong> (half-life
            decay), <strong>consolidation</strong> (lineage version — system-revisit
            signal), and <strong>conceptual</strong> (tag/entity coverage). Weights sum to
            1.0 by default; rows whose weighted score falls below the survival threshold
            get archived on the next sweep call. <code>dry_run=True</code> previews the
            decision without writing. Math decides what stays — not an LLM judge.
          </p>

          <h3 id="audit-link" className="h3">Audit & lineage</h3>
          <p>
            Every <code>Memory</code> row carries a <code>(status, version, lineage_id)</code>{' '}
            triple. Updates produce a new row with <code>version + 1</code>; the prior row
            flips to <code>archived</code> rather than being destroyed. The full chain stays
            readable, so "what did the agent know about X at any point in the past" is one
            query. <a className="inline" href="audit.html">Read more →</a>
          </p>

          <h2 id="different" className="h2">What makes it different?</h2>
          <ul>
            <li>
              <strong>Bring your own database.</strong> sqlite-vec today; Postgres / Qdrant
              / Pinecone / Weaviate via the same <code>Storage</code> Protocol. The{' '}
              <code>answer()</code> API is identical across all backends.
            </li>
            <li>
              <strong><code>answer()</code> is agentic, not just retrieval.</strong> Mem0
              returns a list of memory dicts and expects you to wire your own RAG. MemGC's
              spearhead runs the full PRISM loop and returns synthesized text plus the
              evidence — one method, one call, one stable return type.
            </li>
            <li>
              <strong>Entity index built in.</strong> Ported from Mem0's spaCy extractor +
              co-occurrence edge graph, but folded into <code>answer()</code> as a SQL
              pre-narrow before vec/BM25 runs. Drops the search universe from millions to
              hundreds per query — the mechanism that keeps accuracy high at scale.
            </li>
            <li>
              <strong>Privacy by construction.</strong> Pure Python library, no daemon, no
              telemetry, no SaaS endpoint. Drop the database and the entire MemGC state is
              gone.
            </li>
            <li>
              <strong>Audit-trail-by-default.</strong> Every row has a version chain.
              Updates archive the prior row rather than overwrite. Replaying any past state
              is one SELECT.
            </li>
            <li>
              <strong>Calibrated decay you can tune.</strong> The 4-component score is
              documented, the half-life is documented, the weights are caller-tunable. No
              LLM-as-judge for "is this still relevant" — you get math.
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
            Three ideas shape every product decision. When something in the API feels
            unusual,{' '}
            <em style={{color:'var(--ink-3)', fontStyle:'italic'}}> "why did they do it like that?"</em> — these are the answer.
          </p>

          <h3 className="h3">One method per category</h3>
          <p>
            Five public primitives. No <code>extract_basic</code> / <code>extract_advanced</code>{' '}
            siblings, no <code>retrieve()</code> + <code>retrieve_with_rerank()</code>{' '}
            options. Every tuning knob, every prompt iteration, every regression test goes
            into the one method. <code>answer()</code> always runs the full PRISM loop; if
            a question is simple, the loop costs ~80s — that's the price of being
            best-in-world for the category.
          </p>

          <h3 className="h3">Math, not vibes</h3>
          <p>
            Forgetting is a math problem, not a judgment problem. <code>sweep()</code>{' '}
            computes a deterministic 4-component weighted score and archives whatever falls
            below threshold. No LLM judge says "is this still relevant" — judges
            hallucinate, drift, and cost money. A documented formula doesn't.
          </p>

          <Callout type="note" title="Why this matters">
            Auditors, regulators, and your own future debugging self will thank you for a
            forgetting policy that runs identically every time.{' '}
            <code>(weights, half_life)</code> in, archived set out.
          </Callout>

          <h3 className="h3">Stateless by construction</h3>
          <p>
            MemGC stores nothing of its own. Your data lives in <em>your</em> SQLite file
            (Tier 1) or <em>your</em> Postgres database (Tier 2, roadmap). MemGC manages
            the tables inside it and never touches the rest. Drop the database, the entire
            MemGC state is gone — there's no separate cache, no daemon, no remote endpoint
            phoning home.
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
