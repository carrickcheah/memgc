// LongMemEval benchmark page
function LongMemEval() {
  const shell = useShell();
  const tocItems = [
    { id: 'tldr', label: 'TL;DR' },
    { id: 'numbers', label: 'The numbers' },
    { id: 'per-type', label: 'Per question_type' },
    { id: 'config', label: 'Locked configuration' },
    { id: 'context', label: 'How it compares' },
    { id: 'integrity', label: 'Benchmark integrity disclosure' },
    { id: 'reproduction', label: 'Reproduction recipe' },
  ];

  const reproCode = {
    code: `<span style="color:#7A6E63"># 1. Get the dataset (277 MB JSON from HuggingFace)</span>
<span style="color:#A89B8E">$</span> <span style="color:oklch(0.62 0.14 45)">mkdir</span> -p /tmp/longmemeval-data
<span style="color:#A89B8E">$</span> curl -fsSL -o /tmp/longmemeval-data/longmemeval_s_cleaned.json \\
    https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_s_cleaned.json

<span style="color:#7A6E63"># 2. Clone, set Azure embedding env vars, run the locked config</span>
<span style="color:#A89B8E">$</span> git clone https://github.com/carrickcheah/memgc <span style="color:#7A6E63">&amp;&amp;</span> <span style="color:oklch(0.62 0.14 45)">cd</span> memgc/rust-now

<span style="color:#A89B8E">$</span> <span style="color:oklch(0.62 0.14 45)">AZURE_EMBEDDING_API_KEY</span>=&lt;your-key&gt; \\
  <span style="color:oklch(0.62 0.14 45)">AZURE_EMBEDDING_ENDPOINT</span>=https://&lt;resource&gt;.cognitiveservices.azure.com \\
  <span style="color:oklch(0.62 0.14 45)">AZURE_EMBEDDING_DEPLOYMENT</span>=text-embedding-3-large \\
  <span style="color:oklch(0.62 0.14 45)">AZURE_EMBEDDING_API_VERSION</span>=2023-05-15 \\
  cargo run --release --example longmemeval -- \\
    --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \\
    --subset held-out \\
    --vector-weight 0.7 --bm25-weight 0.3 --candidate-multiplier 3

<span style="color:#7A6E63"># Wall time: ~54 minutes (450 questions × ~7s each, dominated by Azure round-trips)</span>`,
    raw: `# 1. Get the dataset (277 MB JSON from HuggingFace)
$ mkdir -p /tmp/longmemeval-data
$ curl -fsSL -o /tmp/longmemeval-data/longmemeval_s_cleaned.json \\
    https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_s_cleaned.json

# 2. Clone, set Azure embedding env vars, run the locked config
$ git clone https://github.com/carrickcheah/memgc && cd memgc/rust-now

$ AZURE_EMBEDDING_API_KEY=<your-key> \\
  AZURE_EMBEDDING_ENDPOINT=https://<resource>.cognitiveservices.azure.com \\
  AZURE_EMBEDDING_DEPLOYMENT=text-embedding-3-large \\
  AZURE_EMBEDDING_API_VERSION=2023-05-15 \\
  cargo run --release --example longmemeval -- \\
    --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \\
    --subset held-out \\
    --vector-weight 0.7 --bm25-weight 0.3 --candidate-multiplier 3

# Wall time: ~54 minutes (450 questions × ~7s each, dominated by Azure round-trips)`,
  };

  const configCode = {
    code: `RetrieveConfig {
    limit: <span style="color:#7A6E63">10</span>,
    vector_weight: <span style="color:#7A6E63">0.7</span>,         <span style="color:#7A6E63">// dev sweep picked 0.7 over the 0.6 default</span>
    bm25_weight: <span style="color:#7A6E63">0.3</span>,           <span style="color:#7A6E63">// pairs to sum to 1.0</span>
    candidate_multiplier: <span style="color:#7A6E63">3</span>,    <span style="color:#7A6E63">// each channel fetches 3× limit</span>
}`,
    raw: `RetrieveConfig {
    limit: 10,
    vector_weight: 0.7,         // dev sweep picked 0.7 over the 0.6 default
    bm25_weight: 0.3,           // pairs to sum to 1.0
    candidate_multiplier: 3,    // each channel fetches 3× limit
}`,
  };

  return (
    <div className="app">
      <Topbar section="benchmark" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="longmemeval" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Validation</span>
            <span className="sep">/</span>
            <span>LongMemEval</span>
          </div>

          <div className="eyebrow">Validation · 2026-05-05 · <strong>Retracted 2026-05-07</strong></div>
          <h1 className="h1">LongMemEval — <em>retracted.</em></h1>
          <p className="lede">
            The previously published <strong>R@5 = 0.984</strong> on the 450-question LongMemEval-S
            held-out split was withdrawn on 2026-05-07. The validation doc referenced
            {' '}<code>RetrieveConfig</code> fields (<code>vector_weight</code> /{' '}
            <code>bm25_weight</code>) that no longer exist on the current pipeline, so the
            published reproduction command no longer runs. An independent re-measurement
            against the current RRF-based pipeline returned <strong>R@5 ≈ 0.20</strong>, an
            order of magnitude below the figure below. The body of this page is retained as
            audit trail; do not cite the numbers.
          </p>

          <Callout type="warning" title="Benchmark retracted — do not cite">
            <p style={{margin:'0 0 8px'}}>
              <strong>What happened:</strong> the &quot;locked&quot; config documented below
              uses <code>RetrieveConfig</code> field names that were renamed when the retrieval
              pipeline switched from weighted-sum to RRF (<code>rrf_k</code> /{' '}
              <code>rrf_weight</code> / <code>cosine_weight</code>). The reproduction command's
              <code> --vector-weight</code> / <code>--bm25-weight</code> flags are no longer
              accepted by the harness. The 0.984 number was measured against an older fusion
              strategy and never re-validated.
            </p>
            <p style={{margin:'0 0 8px'}}>
              <strong>Independent re-measurement:</strong> R@5 ≈ 0.20 against the current
              pipeline. That number is also preliminary and not yet a publishable headline —
              it indicates only that the published 0.984 is wrong, not the true performance
              of the retrieval stack.
            </p>
            <p style={{margin:0}}>
              <strong>Status:</strong> a corrected number is pending a re-run with the current
              <code> RetrieveConfig</code> on the held-out 450 (or a fresh equivalent split if
              contamination cannot be ruled out). Until that lands, MemGC has no publishable
              LongMemEval result.
            </p>
          </Callout>

          <div style={{display:'flex', gap:10, marginBottom:36, flexWrap:'wrap'}}>
            <span className="tag-pill" style={{background:'var(--accent-soft)', color:'var(--accent-ink)'}}>
              <Icon name="shield" size={12} stroke={2} /> Retracted 2026-05-07
            </span>
            <span className="tag-pill">
              <Icon name="clock" size={12} stroke={2} /> Pending re-run
            </span>
            <span className="tag-pill">
              <Icon name="sparkle" size={12} stroke={2} /> R@5 ≈ 0.20 (re-measurement, preliminary)
            </span>
          </div>

          <h2 id="retracted-original" className="h2" style={{marginTop:48}}>Original page below — retained for audit only</h2>
          <p style={{color:'var(--ink-3)', fontStyle:'italic'}}>
            Every value in the sections that follow (the headline 0.984, the per-K table, the
            per-question-type breakdown, the comparison vs mempalace) is part of the retracted
            claim and must not be cited.
          </p>

          <h2 id="tldr" className="h2">TL;DR</h2>
          <p>
            450 questions. Each question hides its answer somewhere in ~50 past conversation
            sessions (~25,000 tokens of haystack per question). For each question, MemGC
            ingests every session as a Memory row, embeds them via Azure{' '}
            <code>text-embedding-3-large</code>, runs hybrid retrieval, and we check whether any
            of the top-5 results matches the labelled answer-session ids. <strong>443 out of 450
            questions correct.</strong>
          </p>

          <Callout type="info" title="Caveat: this is recall, not end-to-end QA">
            Most published competitor numbers (Mem0 93.4%, Mastra 94.87%, EverMemOS 83.0%) are
            <em> end-to-end answer accuracy</em> through a full RAG pipeline including the LLM
            generation step. MemGC's 98.4% is <em>retrieval recall@5</em> — did we surface the
            right session, ignoring whether the LLM then composed a correct answer. They're
            related but not directly comparable.
          </Callout>

          <h2 id="numbers" className="h2">The numbers</h2>
          <p>
            From the raw harness output (<code>docs/validation/2026-05-05-longmemeval-held-out.md</code>):
          </p>

          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontFamily:'var(--font-mono)', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>K</th>
                  <th style={{padding:'10px 14px'}}>R@K</th>
                  <th style={{padding:'10px 14px'}}>NDCG@K</th>
                </tr>
              </thead>
              <tbody>
                {[
                  ['1', '0.904', '0.904'],
                  ['3', '0.969', '0.919'],
                  ['5', '0.984', '0.933', true],
                  ['10', '0.991', '0.943'],
                  ['30', '0.996', '0.946'],
                  ['50', '1.000', '0.947'],
                ].map(([k, rk, ndcg, hl]) => (
                  <tr key={k} style={{borderBottom:'1px solid var(--line)', background: hl ? 'var(--accent-soft)' : 'transparent'}}>
                    <td style={{padding:'10px 14px 10px 0', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{k}{hl && ' ←'}</td>
                    <td style={{padding:'10px 14px', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{rk}</td>
                    <td style={{padding:'10px 14px', color:'var(--ink-2)'}}>{ndcg}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:16, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              Held-out 450 questions. K=5 is the published headline; K=50 hits 1.000 because the haystack averages ~50 sessions per question.
            </figcaption>
          </figure>

          <h2 id="per-type" className="h2">Per question_type</h2>
          <p>
            LongMemEval splits questions across six categories that test different memory
            abilities. MemGC scores 1.000 on three of them and 0.94+ on all of them — but the
            residual misses cluster:
          </p>

          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Question type</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>n</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>R@5</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>R@10</th>
                </tr>
              </thead>
              <tbody style={{fontFamily:'var(--font-mono)', fontSize:13}}>
                {[
                  ['knowledge-update', 69, '1.000', '1.000'],
                  ['multi-session', 115, '1.000', '1.000'],
                  ['single-session-user', 63, '1.000', '1.000'],
                  ['temporal-reasoning', 124, '0.976', '1.000'],
                  ['single-session-preference', 25, '0.960', '0.960'],
                  ['single-session-assistant', 54, '0.944', '0.944'],
                ].map(([qt, n, r5, r10]) => (
                  <tr key={qt} style={{borderBottom:'1px solid var(--line)'}}>
                    <td style={{padding:'10px 14px 10px 0'}}>{qt}</td>
                    <td style={{padding:'10px 14px', textAlign:'right', color:'var(--ink-3)'}}>{n}</td>
                    <td style={{padding:'10px 14px', textAlign:'right'}}>{r5}</td>
                    <td style={{padding:'10px 14px', textAlign:'right'}}>{r10}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:16, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              7 of 450 misses concentrate in single-session-assistant (3 misses) and temporal-reasoning (3 misses).
            </figcaption>
          </figure>

          <p>
            <strong>Why <code>single-session-assistant</code> is the hardest category:</strong>{' '}
            our session document is built from <em>user</em> turns only (matching mempalace's
            baseline). Questions whose answer hides in the assistant's reply require either
            ingesting assistant turns too, or a richer per-turn representation. Logged as a
            v0.1 follow-up.
          </p>

          <h2 id="config" className="h2">Locked configuration</h2>
          <p>
            The configuration was tuned on the 50-question dev split, locked, then run once on
            the 450-question held-out split. Tuning the config on the held-out partition is the
            standard way to inflate benchmark numbers — we explicitly didn't.
          </p>
          <CodeBlock filename="memgc_core::retrieve::RetrieveConfig" code={configCode.code} raw={configCode.raw} />

          <ul>
            <li><strong>Embedder</strong>: Azure OpenAI <code>text-embedding-3-large</code>, 3072-dim</li>
            <li><strong>Storage</strong>: <code>InMemoryStorage</code> (brute-force cosine + in-process BM25)</li>
            <li><strong>Granularity</strong>: session — one Memory per haystack session, content = concatenation of user turns</li>
            <li><strong>LLM rerank</strong>: <strong>none</strong> — pure retrieval</li>
          </ul>

          <h2 id="context" className="h2">How it compares</h2>
          <p>
            Most public LongMemEval numbers are <em>end-to-end QA accuracy</em>; ours is{' '}
            <em>retrieval recall</em>. The two metrics measure different things, but here's the
            field for context:
          </p>

          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>System</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>Score</th>
                  <th style={{padding:'10px 14px'}}>Metric shape</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13}}>
                {[
                  ['Mastra', '94.87%', 'end-to-end QA accuracy'],
                  ['Mem0 (token-efficient)', '93.4%', 'end-to-end QA accuracy'],
                  ['ByteRover', '92.2%', 'end-to-end QA accuracy'],
                  ['EverMemOS', '83.0%', 'end-to-end QA accuracy'],
                  ['Zep / Graphiti', '71.2%', 'end-to-end QA accuracy'],
                  ['OpenAI ChatGPT memory', '52.9%', 'end-to-end QA accuracy'],
                  ['mempalace (raw)', '~50% R@5', 'retrieval recall'],
                  ['mempalace (hybrid_v4)', '~79% R@5', 'retrieval recall'],
                  ['MemGC', '98.4% R@5', 'retrieval recall'],
                ].map(([sys, score, metric], i) => {
                  const hl = sys === 'MemGC';
                  return (
                    <tr key={sys} style={{borderBottom:'1px solid var(--line)', background: hl ? 'var(--accent-soft)' : 'transparent'}}>
                      <td style={{padding:'10px 14px 10px 0', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{hl && '★ '}{sys}</td>
                      <td style={{padding:'10px 14px', textAlign:'right', fontFamily:'var(--font-mono)', fontWeight: hl ? 600 : 400, color: hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{score}</td>
                      <td style={{padding:'10px 14px', color:'var(--ink-3)', fontSize:12}}>{metric}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            <figcaption style={{marginTop:16, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              Most others' scores are answer accuracy (LLM in the loop). MemGC's 0.984 is whether the right session was found. A fair head-to-head re-runs mempalace with text-embedding-3-large.
            </figcaption>
          </figure>

          <h2 id="integrity" className="h2">Benchmark integrity disclosure</h2>
          <p>Mirrors mempalace's pattern. Every claim a reviewer might press on, stated explicitly:</p>

          <h3 className="h3">What was tuned on dev-50</h3>
          <ul>
            <li><code>vector_weight</code> swept over {`{0.0, 0.5, 0.6, 0.7}`} (paired so the BM25 weight summed to 1.0)</li>
            <li><code>candidate_multiplier</code> not swept — left at default 3</li>
            <li>BM25 token-bucket boundaries not tuned — default Mem0 bands</li>
            <li>Embedder not swept — Azure <code>text-embedding-3-large</code> only</li>
            <li>All other <code>RetrieveConfig</code> fields unchanged from default apart from <code>limit = 10</code></li>
          </ul>

          <h3 className="h3">What was measured on held-out 450</h3>
          <ul>
            <li>The <code>0.7 / 0.3 / 3</code> configuration locked from the dev sweep — no re-tuning between dev and held-out runs</li>
            <li>A single execution; no "best of N" selection</li>
            <li>The reproduction command (below) invoked <code>--subset held-out</code> exactly once</li>
          </ul>

          <h3 className="h3">Was an LLM rerank used?</h3>
          <p>
            <strong>No.</strong> The headline R@5 = 0.984 is pure retrieval. No generative
            reranker, no LLM judge, no abstention layer. Embedder produces a vector, the cosine +
            BM25 channels rank candidates, and the top-K session_ids are scored against the
            labelled <code>answer_session_ids</code>. Nothing else.
          </p>

          <h3 className="h3">Data provenance</h3>
          <ul>
            <li><code>longmemeval_s_cleaned.json</code> downloaded from <a className="inline" href="https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned" target="_blank" rel="noreferrer">huggingface.co/datasets/xiaowu0162/longmemeval-cleaned</a></li>
            <li><code>lme_split_50_450.json</code> copied verbatim from <code>mempalace/benchmarks/</code> so the held-out 450 are bit-for-bit identical to mempalace's</li>
          </ul>

          <h2 id="reproduction" className="h2">Reproduction recipe</h2>
          <p>
            Anyone with an Azure OpenAI deployment can re-run the held-out 450 and get the same
            R@5 = 0.984. Cost: ~$1-2 of embedder calls; wall time: ~54 minutes.
          </p>
          <CodeBlock filename="bash" code={reproCode.code} raw={reproCode.raw} />

          <Callout type="note" title="Why so slow?">
            Most of the 54 minutes is Azure round-trips. Each question fans out 3-4 batched
            embedder calls; ~6 seconds of wall time per question is "waiting for the network."
            Less than 1 second is the actual cosine + BM25 work in Rust. A future optimization
            pass could bring this down to ~8 minutes by parallelizing embedder calls across
            questions.
          </Callout>

          <Feedback />
          <PageFoot
            prev={{ label: 'API reference', href: 'api.html' }}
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
ReactDOM.createRoot(document.getElementById('root')).render(<LongMemEval />);
