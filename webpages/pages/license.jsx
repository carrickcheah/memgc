// License page — Apache 2.0 explanation
function License() {
  const shell = useShell();
  const tocItems = [
    { id: 'tldr', label: 'TL;DR' },
    { id: 'why', label: 'Why Apache 2.0?' },
    { id: 'what-can', label: 'What you can do' },
    { id: 'what-cant', label: 'What you cannot do' },
    { id: 'patent', label: 'The patent grant' },
    { id: 'comparison', label: 'How it compares to MIT, GPL, BSL' },
    { id: 'commercial', label: 'Commercial use' },
  ];

  return (
    <div className="app">
      <Topbar section="docs" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="license" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Project</span>
            <span className="sep">/</span>
            <span>License</span>
          </div>

          <div className="eyebrow">Project</div>
          <h1 className="h1">License — <em>Apache 2.0.</em></h1>
          <p className="lede">
            AgentGC ships under the Apache License 2.0 — open source, with an explicit patent
            grant. Free for commercial use. Free for redistribution. No copyleft. The same
            license used by Kubernetes, Kafka, Spark, Postgres-on-Kubernetes, and most modern
            infrastructure software.
          </p>

          <div style={{display:'flex', gap:10, marginBottom:36, flexWrap:'wrap'}}>
            <span className="tag-pill" style={{background:'oklch(0.62 0.12 150 / 0.10)', color:'oklch(0.45 0.12 150)'}}>
              <Icon name="check" size={12} stroke={2}/> Free commercial use
            </span>
            <span className="tag-pill" style={{background:'oklch(0.62 0.12 150 / 0.10)', color:'oklch(0.45 0.12 150)'}}>
              <Icon name="check" size={12} stroke={2}/> Patent grant included
            </span>
            <span className="tag-pill" style={{background:'oklch(0.62 0.12 150 / 0.10)', color:'oklch(0.45 0.12 150)'}}>
              <Icon name="check" size={12} stroke={2}/> No copyleft
            </span>
          </div>

          <h2 id="tldr" className="h2">TL;DR</h2>
          <p>
            You can use AgentGC for whatever you want — personal projects, internal company
            tools, commercial SaaS, sold software. Inside your own products. Inside products you
            sell. Inside closed-source code. The only obligations: keep the copyright notice and
            the license text where you can find them, and don't sue contributors over their own
            patents.
          </p>

          <h2 id="why" className="h2">Why Apache 2.0?</h2>
          <p>
            Most permissive open-source software uses one of two licenses: MIT or Apache 2.0. We
            chose Apache 2.0 specifically because of the <strong>explicit patent grant</strong> in
            section 3.
          </p>
          <p>
            MIT is silent on patents. That silence is fine in 99% of cases — but corporate legal
            teams reviewing dependencies for production use ask the question:{' '}
            <em style={{color:'var(--ink-3)', fontStyle:'italic'}}>"Could a contributor sue us for using their patent that's embedded in their contribution?"</em>{' '}
            Under MIT, the answer is "probably not, but it's not explicitly addressed." Under
            Apache 2.0, the answer is "no, contributors waive that right."
          </p>
          <p>
            For a memory library that will sit inside production AI agents at companies with
            patent portfolios, that explicit waiver is the difference between a frictionless
            adoption and a 6-month legal review.
          </p>

          <h2 id="what-can" className="h2">What you can do</h2>
          <ul>
            <li><strong>Use it</strong> — in any project, personal or commercial</li>
            <li><strong>Modify it</strong> — change anything you want, keep your changes private or share them</li>
            <li><strong>Distribute it</strong> — bundle into your own software, redistribute with or without modifications</li>
            <li><strong>Sell it</strong> — sell software that includes AgentGC, sell a service that runs AgentGC, sell a fork</li>
            <li><strong>Patent your modifications</strong> — additions you make are yours; the patent grant only covers AgentGC's original code</li>
            <li><strong>Use it in closed-source software</strong> — Apache 2.0 is non-copyleft. Your code stays your code.</li>
          </ul>

          <h2 id="what-cant" className="h2">What you cannot do</h2>
          <ul>
            <li><strong>Hold us liable</strong> — section 7 disclaims all warranties. AgentGC is provided "as is."</li>
            <li><strong>Sue contributors over their contributions' patents</strong> — section 3 includes an automatic patent license termination clause. If you initiate patent litigation against a contributor over the Work, your patent license terminates.</li>
            <li><strong>Use the AgentGC trademark / name without permission</strong> — section 6 specifically excludes trademark grants. You can fork the code; you can't call your fork "AgentGC."</li>
            <li><strong>Remove the copyright notice</strong> — section 4(c) requires you to retain copyright, patent, trademark, and attribution notices in the Source form of any Derivative Works.</li>
          </ul>

          <h2 id="patent" className="h2">The patent grant</h2>
          <p>
            Section 3 of Apache 2.0, in plain English:
          </p>
          <Callout type="note" title="Plain-English summary of the patent grant">
            Every contributor (including the original authors) automatically grants every user a
            free, irrevocable, worldwide license to any patents they hold that cover their
            contributions. <strong>Catch:</strong> if you sue any contributor over those patents,
            your license terminates immediately. The clause is symmetric — protects users from
            contributor lawsuits, and protects contributors from being sued over their open
            contributions.
          </Callout>

          <h2 id="comparison" className="h2">How it compares to MIT, GPL, BSL</h2>

          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}></th>
                  <th style={{padding:'10px 14px'}}>MIT</th>
                  <th style={{padding:'10px 14px'}}>Apache 2.0 ★</th>
                  <th style={{padding:'10px 14px'}}>GPLv3</th>
                  <th style={{padding:'10px 14px'}}>BSL</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13}}>
                {[
                  ['Commercial use allowed', '✓', '✓', '✓', '✓ (with restrictions)'],
                  ['Modifications allowed', '✓', '✓', '✓', '✓'],
                  ['Closed-source forks', '✓', '✓', '✗ (must publish source)', '~ (time-limited)'],
                  ['Explicit patent grant', '✗', '✓', '✓', '~ (varies)'],
                  ['Used by', 'React, Vue, Express', 'K8s, Kafka, Postgres, AgentGC', 'Linux, GCC, MariaDB', 'CockroachDB, MariaDB enterprise'],
                ].map(([row, mit, apache, gpl, bsl], i) => (
                  <tr key={row} style={{borderBottom:'1px solid var(--line)', background: i === 4 ? 'transparent' : (apache.includes('✓') && mit.includes('✓') ? 'transparent' : 'transparent')}}>
                    <td style={{padding:'10px 14px 10px 0', color:'var(--ink-3)', fontSize:12.5}}>{row}</td>
                    <td style={{padding:'10px 14px', textAlign: 'center'}}>{mit}</td>
                    <td style={{padding:'10px 14px', textAlign: 'center', background:'var(--accent-soft)', color:'var(--accent-ink)', fontWeight:600}}>{apache}</td>
                    <td style={{padding:'10px 14px', textAlign: 'center'}}>{gpl}</td>
                    <td style={{padding:'10px 14px', textAlign: 'center'}}>{bsl}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:16, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              Apache 2.0 is the modern default for infrastructure libraries — same protections as MIT, plus the patent grant.
            </figcaption>
          </figure>

          <h2 id="commercial" className="h2">Commercial use</h2>
          <p>
            Yes. Without restriction. Build a product on top of AgentGC and sell it. Run a SaaS
            powered by AgentGC and charge for it. Bundle AgentGC into a closed-source enterprise
            product. All of these are explicitly allowed.
          </p>
          <p>
            What we'd appreciate (not required, just good open-source citizenship):
          </p>
          <ul>
            <li>Send a PR if you fix something — keeps the upstream healthy</li>
            <li>If you publicly compare your product to AgentGC, point at the README so readers can verify your claims</li>
            <li>If you build a hosted version of AgentGC, consider supporting the project (sponsorship link in the GitHub README)</li>
          </ul>

          <Callout type="info" title="Future cloud / enterprise tier">
            The open-source library is free forever, no strings. We're considering a paid managed
            cloud and an enterprise tier (SSO, dashboards, support contract) — both will be
            separate deliverables, not retroactive license changes. The Apache 2.0 grant on the
            open-source library is permanent.
          </Callout>

          <p style={{marginTop:32, color:'var(--ink-3)', fontSize:14}}>
            Full license text:{' '}
            <a className="inline" href="https://github.com/carrickcheah/agentgc/blob/main/LICENSE" target="_blank" rel="noreferrer">
              github.com/carrickcheah/agentgc/blob/main/LICENSE
            </a>
            . Or the canonical Apache 2.0 text at{' '}
            <a className="inline" href="https://www.apache.org/licenses/LICENSE-2.0" target="_blank" rel="noreferrer">
              apache.org/licenses/LICENSE-2.0
            </a>.
          </p>

          <Feedback />
          <PageFoot
            prev={{ label: 'Audit & lineage', href: 'audit.html' }}
          />
        </article>
        <TOC items={tocItems} />
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<License />);
