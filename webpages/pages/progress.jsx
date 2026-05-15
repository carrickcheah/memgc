// LoCoMo bench progress page — week-by-week score history
function Progress() {
  const shell = useShell();
  const tocItems = [
    { id: 'latest', label: 'Latest run (2026-05-15)' },
    { id: 'trajectory', label: 'Conv-1 trajectory' },
    { id: 'best', label: 'All-time best per conv' },
    { id: 'method', label: 'Methodology' },
  ];

  // Today's batch3 run — three conversations finished, rest still running.
  const latest = [
    { conv: 'conv-0', score: '104/139', pct: '74.8%', mh: '15/32', tm: '32/37', sh: '57/70', tokIn: '53,376', tokOut: '4,699', p50: '67.25s', p95: '184.64s', elapsed: '4151.7s', status: 'done' },
    { conv: 'conv-1', score: '73/81',   pct: '90.1%', mh: '9/11',  tm: '26/26', sh: '38/44', tokIn: '55,626', tokOut: '4,558', p50: '70.98s', p95: '172.64s', elapsed: '2452.4s', status: 'done', hl: true },
    { conv: 'conv-2', score: '116/144', pct: '80.6%', mh: '17/31', tm: '24/27', sh: '75/86', tokIn: '63,175', tokOut: '4,584', p50: '66.60s', p95: '159.48s', elapsed: '4043.8s', status: 'done' },
    { conv: 'conv-3', status: 'running' },
    { conv: 'conv-4', status: 'running' },
    { conv: 'conv-5', status: 'running' },
    { conv: 'conv-6', status: 'running' },
    { conv: 'conv-7', status: 'running' },
    { conv: 'conv-8', status: 'running' },
    { conv: 'conv-9', status: 'running' },
  ];

  // Conv-1 chronological history — every full run with a FINAL block.
  const trajectory = [
    { date: '2026-05-10', label: 'v0.3.5 baseline',         score: '53/81', pct: '65.4%', mh: '8/11', tm: '24/26', sh: '21/44', notes: 'Before snippet probe + reranker' },
    { date: '2026-05-10', label: 'Snippet probe',            score: '59/81', pct: '72.8%', mh: '8/11', tm: '24/26', sh: '27/44', notes: '34/81 questions fired a probe' },
    { date: '2026-05-10', label: 'Reranker on',              score: '60/81', pct: '74.1%', mh: '8/11', tm: '22/26', sh: '30/44', notes: 'Cross-encoder default-on' },
    { date: '2026-05-11', label: 'BGE fixes (partial run)',  score: '63/79', pct: '79.7%', mh: '9/11', tm: '25/26', sh: '29/42', notes: 'Run aborted at Q79 (Azure network)' },
    { date: '2026-05-11', label: 'Fix #1–#16 full',          score: '70/81', pct: '86.4%', mh: '7/11', tm: '25/26', sh: '38/44', notes: 'PRISM end-to-end pipeline fixes' },
    { date: '2026-05-14', label: 'Fix #32 hold-the-line',    score: '70/81', pct: '86.4%', mh: '8/11', tm: '25/26', sh: '37/44', notes: 'Selector tightening — no regression' },
    { date: '2026-05-15', label: 'Batch-3 (latest)',         score: '73/81', pct: '90.1%', mh: '9/11', tm: '26/26', sh: '38/44', notes: 'Best yet · temporal 100%', hl: true },
  ];

  // All-time best per conversation. conv-0/1/2 are this week's batch-3 runs;
  // conv-3 through conv-9 have no completed run yet — bench is still running.
  const allTimeBest = [
    { conv: 'conv-0', best: '104/139 (74.8%)', date: '2026-05-15', status: 'done' },
    { conv: 'conv-1', best: '73/81 (90.1%)',   date: '2026-05-15', status: 'done' },
    { conv: 'conv-2', best: '116/144 (80.6%)', date: '2026-05-15', status: 'done' },
    { conv: 'conv-3', best: '—', date: '—', status: 'running' },
    { conv: 'conv-4', best: '—', date: '—', status: 'running' },
    { conv: 'conv-5', best: '—', date: '—', status: 'running' },
    { conv: 'conv-6', best: '—', date: '—', status: 'running' },
    { conv: 'conv-7', best: '—', date: '—', status: 'running' },
    { conv: 'conv-8', best: '—', date: '—', status: 'running' },
    { conv: 'conv-9', best: '—', date: '—', status: 'running' },
  ];

  const figureStyle = { margin: '16px 0 32px', padding: '24px 28px', background: 'var(--bg-elev)', border: '1px solid var(--line)', borderRadius: 12 };
  const tableStyle = { width: '100%', borderCollapse: 'collapse', fontSize: 13 };
  const theadStyle = { borderBottom: '1px solid var(--line-2)', color: 'var(--ink-3)', textAlign: 'left' };
  const figcapStyle = { marginTop: 16, fontSize: 12.5, color: 'var(--ink-3)', fontStyle: 'italic', fontFamily: 'var(--font-serif)', textAlign: 'center' };

  return (
    <div className="app">
      <Topbar section="benchmark" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="progress" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Validation</span>
            <span className="sep">/</span>
            <span>Progress</span>
          </div>

          <div className="eyebrow">Validation · updated 2026-05-15</div>
          <h1 className="h1">Progress — <em>conv-1 at 73/81 (90.1%).</em></h1>
          <p className="lede">
            Tracking MemGC's LoCoMo bench scores as the library evolves. Each row below is a
            full <code>=== FINAL ===</code> block from a real run — same prompts, same locked
            PRISM loop, same Azure GPT-5.5 endpoint. Numbers move when the prompts move.
          </p>

          <div style={{display:'flex', gap:10, marginBottom:36, flexWrap:'wrap'}}>
            <span className="tag-pill" style={{background:'var(--accent-soft)', color:'var(--accent-ink)'}}>
              <Icon name="sparkle" size={12} stroke={2} /> conv-1 = 90.1%
            </span>
            <span className="tag-pill">
              <Icon name="arrowUp" size={12} stroke={2} /> +24.7 pts in 5 days
            </span>
            <span className="tag-pill">
              <Icon name="clock" size={12} stroke={2} /> p50 ≈ 70s / question
            </span>
            <span className="tag-pill">
              <Icon name="check" size={12} stroke={2} /> Reproducible
            </span>
          </div>

          <h2 id="latest" className="h2">Latest run — 2026-05-15 batch-3</h2>
          <p>
            Today's run is sequenced as one process per conversation with{' '}
            <code>--concurrency 3</code> (three PRISM questions in flight at a time). conv-0,
            conv-1, and conv-2 finished cleanly; conv-3 through conv-9 are still running as of
            this writing.
          </p>

          <figure style={figureStyle}>
            <div style={{overflowX:'auto'}}>
              <table style={tableStyle}>
                <thead>
                  <tr style={theadStyle}>
                    <th style={{padding:'10px 12px 10px 0'}}>Conv</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>Score</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>multi-hop</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>temporal</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>single-hop</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>in/Q</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>out/Q</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>p50</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>p95</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>elapsed</th>
                  </tr>
                </thead>
                <tbody style={{fontFamily:'var(--font-mono)'}}>
                  {latest.map(r => (
                    <tr key={r.conv} style={{borderBottom:'1px solid var(--line)', background: r.hl ? 'var(--accent-soft)' : 'transparent'}}>
                      <td style={{padding:'10px 12px 10px 0', fontWeight: r.hl ? 600 : 400, color: r.hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{r.hl && '★ '}{r.conv}</td>
                      {r.status === 'done' ? (
                        <>
                          <td style={{padding:'10px 12px', textAlign:'right', fontWeight: r.hl ? 600 : 400, color: r.hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{r.score} ({r.pct})</td>
                          <td style={{padding:'10px 12px', textAlign:'right'}}>{r.mh}</td>
                          <td style={{padding:'10px 12px', textAlign:'right'}}>{r.tm}</td>
                          <td style={{padding:'10px 12px', textAlign:'right'}}>{r.sh}</td>
                          <td style={{padding:'10px 12px', textAlign:'right', color:'var(--ink-3)'}}>{r.tokIn}</td>
                          <td style={{padding:'10px 12px', textAlign:'right', color:'var(--ink-3)'}}>{r.tokOut}</td>
                          <td style={{padding:'10px 12px', textAlign:'right'}}>{r.p50}</td>
                          <td style={{padding:'10px 12px', textAlign:'right', color:'var(--ink-3)'}}>{r.p95}</td>
                          <td style={{padding:'10px 12px', textAlign:'right', color:'var(--ink-3)'}}>{r.elapsed}</td>
                        </>
                      ) : (
                        <td colSpan={9} style={{padding:'10px 12px', color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)'}}>running 2026-05-15 — FINAL block pending</td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <figcaption style={figcapStyle}>
              Conv-0/1/2 from the same <code>all-convs-2026-05-15-batch3.log</code> aggregate run. Tokens per Q are bench-side only (judge tokens excluded).
            </figcaption>
          </figure>

          <h2 id="trajectory" className="h2">Conv-1 trajectory — 53/81 → 73/81 in 5 days</h2>
          <p>
            Conv-1 is the canonical iteration target — 81 questions covering all three
            categories, small enough to bench in under an hour, and the only conversation that
            has a full run on every prompt iteration. The arc below is what the prompt fixes,
            the entity index, and the BGE swap actually bought us.
          </p>

          <figure style={figureStyle}>
            <div style={{overflowX:'auto'}}>
              <table style={tableStyle}>
                <thead>
                  <tr style={theadStyle}>
                    <th style={{padding:'10px 12px 10px 0'}}>Date</th>
                    <th style={{padding:'10px 12px'}}>Run</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>Score</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>multi-hop</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>temporal</th>
                    <th style={{padding:'10px 12px', textAlign:'right'}}>single-hop</th>
                    <th style={{padding:'10px 12px'}}>What changed</th>
                  </tr>
                </thead>
                <tbody>
                  {trajectory.map(r => (
                    <tr key={r.date + r.label} style={{borderBottom:'1px solid var(--line)', background: r.hl ? 'var(--accent-soft)' : 'transparent'}}>
                      <td style={{padding:'10px 12px 10px 0', fontFamily:'var(--font-mono)', color:'var(--ink-3)'}}>{r.date}</td>
                      <td style={{padding:'10px 12px', fontWeight: r.hl ? 600 : 400, color: r.hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{r.hl && '★ '}{r.label}</td>
                      <td style={{padding:'10px 12px', textAlign:'right', fontFamily:'var(--font-mono)', fontWeight: r.hl ? 600 : 400, color: r.hl ? 'var(--accent-ink)' : 'var(--ink)'}}>{r.score} ({r.pct})</td>
                      <td style={{padding:'10px 12px', textAlign:'right', fontFamily:'var(--font-mono)'}}>{r.mh}</td>
                      <td style={{padding:'10px 12px', textAlign:'right', fontFamily:'var(--font-mono)'}}>{r.tm}</td>
                      <td style={{padding:'10px 12px', textAlign:'right', fontFamily:'var(--font-mono)'}}>{r.sh}</td>
                      <td style={{padding:'10px 12px', color:'var(--ink-3)'}}>{r.notes}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <figcaption style={figcapStyle}>
              Source: <code>docs/logs/conv1-full-*.log</code>. The 2026-05-11 partial run aborted at Q79 (network blip) but covered the same population; included for completeness.
            </figcaption>
          </figure>

          <h2 id="best" className="h2">All-time best per conv</h2>
          <p>
            One cell per conversation. As conv-3 through conv-9 finish their first runs today
            these cells will populate.
          </p>

          <figure style={figureStyle}>
            <div style={{display:'grid', gridTemplateColumns:'repeat(auto-fit, minmax(180px, 1fr))', gap:12}}>
              {allTimeBest.map(c => (
                <div key={c.conv} style={{padding:'14px 16px', border:'1px solid var(--line)', borderRadius:8, background: c.status === 'done' ? 'var(--accent-soft)' : 'var(--bg)'}}>
                  <div style={{fontSize:12, color:'var(--ink-3)', fontFamily:'var(--font-mono)'}}>{c.conv}</div>
                  <div style={{fontSize:15, marginTop:4, fontWeight:600, color: c.status === 'done' ? 'var(--accent-ink)' : 'var(--ink-3)'}}>{c.best}</div>
                  <div style={{fontSize:11, marginTop:2, color:'var(--ink-3)', fontFamily:'var(--font-mono)'}}>
                    {c.status === 'done' ? c.date : 'running 2026-05-15'}
                  </div>
                </div>
              ))}
            </div>
          </figure>

          <h2 id="method" className="h2">Methodology</h2>
          <p>
            LoCoMo (<a className="inline" href="https://snap-stanford.github.io/locomo/" target="_blank" rel="noreferrer">snap-stanford.github.io/locomo</a>)
            is a 10-conversation memory benchmark. Each conversation carries 81–188 scored
            questions across three categories:
          </p>
          <ul>
            <li><strong>multi-hop</strong> — answer requires combining facts from two or more sessions (e.g. "what did X do after Y happened?").</li>
            <li><strong>temporal</strong> — answer is a date or time expression ("when did X first say Y?"). The hardest category for most memory systems.</li>
            <li><strong>single-hop</strong> — answer lives in a single session and just needs to be retrieved.</li>
          </ul>
          <p>
            Each question goes through the full PRISM loop in <code>mc.answer()</code>: one
            Analyzer call, three Selector⇔Adder iterations (6 calls), N=7 self-consistency on
            the Generator step (7 parallel calls), and one Verifier — <strong>15 LLM calls per
            Q</strong>, plus an LLM-judge call to score the prediction against the gold answer.
            Score, tokens, and p50/p95 latency are the same metrics Mem0 and competitor systems
            report.
          </p>

          <Callout type="info" title='What "batch-3" means'>
            Each conversation's bench is launched with <code>--concurrency 3</code> — three
            PRISM questions in flight at once against Azure GPT-5.5. Higher concurrency hits
            Azure's TPM limit on long-context completions; lower concurrency leaves throughput
            on the table. Three is the sweet spot for this workload.
          </Callout>

          <Callout type="note" title="Reproducing a run">
            From <code>memgc-py/</code>:{' '}
            <code>uv run python examples/locomo_conv1.py --skip-ingest --verbose</code>.
            Full 81-Q wall time is ~40–80 minutes depending on Azure tail latency. A monitor
            script is in <code>scripts/bench-watch</code>.
          </Callout>

          <Feedback />
          <PageFoot
            prev={{ label: 'LongMemEval R@5 = 0.984', href: 'longmemeval.html' }}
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
ReactDOM.createRoot(document.getElementById('root')).render(<Progress />);
