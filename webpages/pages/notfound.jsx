// 404 page
function NotFound() {
  const shell = useShell();
  return (
    <div className="app">
      <Topbar section="docs" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content" style={{textAlign:'center', paddingTop:60}}>
          <div className="eyebrow" style={{margin:'0 auto 24px', display:'inline-block'}}>404</div>
          <h1 className="h1" style={{textAlign:'center'}}>Page not found.</h1>
          <p className="lede" style={{maxWidth:520, margin:'0 auto 36px'}}>
            That URL doesn't match any MemGC docs page. Maybe a typo, maybe an old link.
            Try a search, or head back to the introduction.
          </p>
          <div style={{display:'flex', gap:10, justifyContent:'center', flexWrap:'wrap'}}>
            <a href="index.html" className="btn-primary">
              <Icon name="arrowL" size={13} stroke={2}/> Back to introduction
            </a>
            <button onClick={() => shell.setSearchOpen(true)} className="btn-ghost" style={{border:'1px solid var(--line)'}}>
              <Icon name="search" size={13} stroke={2} style={{marginRight:6}}/> Search the docs
            </button>
          </div>

          <div style={{marginTop:60, textAlign:'left', maxWidth:520, margin:'60px auto 0'}}>
            <div className="eyebrow" style={{marginBottom:12}}>Common destinations</div>
            <div style={{display:'flex', flexDirection:'column', gap:8}}>
              <a href="quickstart.html" className="card" style={{padding:'14px 18px'}}>
                <strong style={{fontSize:14}}>Quickstart</strong>
                <span style={{fontSize:13, color:'var(--ink-3)', display:'block', marginTop:2}}>uv add memgc and your first call</span>
              </a>
              <a href="api.html" className="card" style={{padding:'14px 18px'}}>
                <strong style={{fontSize:14}}>API reference</strong>
                <span style={{fontSize:13, color:'var(--ink-3)', display:'block', marginTop:2}}>The full public surface</span>
              </a>
              <a href="flow.html" className="card" style={{padding:'14px 18px'}}>
                <strong style={{fontSize:14}}>PRISM answer() flow</strong>
                <span style={{fontSize:13, color:'var(--ink-3)', display:'block', marginTop:2}}>The 5-step agentic loop behind mc.answer()</span>
              </a>
              <a href="locomo.html" className="card" style={{padding:'14px 18px'}}>
                <strong style={{fontSize:14}}>LoCoMo conv-1 — 74.1%</strong>
                <span style={{fontSize:13, color:'var(--ink-3)', display:'block', marginTop:2}}>The benchmark numbers</span>
              </a>
              <a href="https://github.com/carrickcheah/memgc" target="_blank" rel="noreferrer" className="card" style={{padding:'14px 18px'}}>
                <strong style={{fontSize:14}}>GitHub</strong>
                <span style={{fontSize:13, color:'var(--ink-3)', display:'block', marginTop:2}}>Source, issues, PRs</span>
              </a>
            </div>
          </div>
        </article>
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<NotFound />);
