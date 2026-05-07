# MemGC docs site

Static React docs for MemGC — design system + format borrowed from
the ClawAgen docs (`ai-agents/webpages`), content rewritten for
MemGC.

## Layout

```
webpages/
├── index.html              ← introduction (loads pages/home.jsx)
├── quickstart.html         ← getting started (loads pages/quickstart.jsx)
├── api.html                ← API reference (loads pages/api.jsx)
├── longmemeval.html        ← LongMemEval benchmark page (R@5 = 0.984 retracted 2026-05-07)
├── audit.html              ← audit & lineage explainer
├── license.html            ← Apache 2.0 explanation
├── 404.html                ← not-found page
├── shell.jsx               ← topbar, sidebar, TOC, code blocks, search overlay
├── styles.css              ← design system (oklch colors, light/dark, fonts)
├── favicon.svg, og-image.svg
├── _headers                ← static-host security + cache headers
├── _redirects              ← `*` → 404
└── pages/
    ├── home.jsx
    ├── quickstart.jsx
    ├── api.jsx
    ├── longmemeval.jsx
    ├── audit.jsx
    ├── license.jsx
    └── notfound.jsx
```

## Local preview

Pure static HTML + in-browser Babel. No build step.

```bash
cd webpages
python3 -m http.server 7700
# → open http://localhost:7700
```

Babel transforms `.jsx` files at request time via the in-browser
`@babel/standalone` runtime (loaded from a CDN). Slow first-paint
(~300-600ms while Babel boots), zero build complexity.

## Production deploy

This is the canonical "drop into a static host" layout — every file
is served as-is. Tested compatible with:

- **Cloudflare Pages** — point to this directory, no build command needed
- **Netlify** — `_headers` + `_redirects` are honored natively
- **Vercel** — works out of the box; `vercel.json` not required
- **GitHub Pages** — works (Pages rewrites `_redirects` semantics
  slightly; the `*` → 404 still works)

The `?v=docs-v1` query strings on `<script>` and `<link>` tags exist
so cache-busting is one find/replace away when content changes.

## Domain

Default OG / canonical URLs use `https://docs.memgc.dev` —
placeholder until a real domain is wired up. To rebrand:

```bash
cd webpages
grep -rl docs.memgc.dev . | xargs sed -i '' 's|docs.memgc.dev|docs.<your-domain>|g'
```

## Theming

- Light theme is default
- `localStorage['memgc-theme'] = 'dark'` switches to dark
- The toggle in the topbar saves the choice
- Theme is applied via the `data-theme` attribute on `<html>` —
  every CSS variable in `styles.css` overrides under
  `[data-theme="dark"]`

## Versioning + cache busting

- All `<script>` and `<link>` tags use `?v=docs-v1` — bump in lockstep
  when content changes meaningfully
- The brand tag in the topbar reads `v0.0.2` to match the PyPI version
- The benchmark page hardcodes the run timestamp + numbers; refresh
  manually when re-running LongMemEval

## Adding a new page

1. Create `pages/<name>.jsx` matching the structure of an existing page
   (component returning `<div className="app">` with `Topbar`,
   `Sidebar`, `<article className="content">`, `TOC`, `SearchOverlay`,
   `TweaksPanel`)
2. Create `<name>.html` mirroring `quickstart.html` with the right
   `<title>`, OG tags, and `<script>` referencing the new JSX
3. Add to `NAV` in `shell.jsx` (the sidebar source)
4. Add to `SEARCH_INDEX` in `shell.jsx` so ⌘K finds it
5. Cross-link from at least one existing page

## Source attribution

Layout, design system (oklch palette, Geist + Instrument Serif +
JetBrains Mono fonts), `Topbar`/`Sidebar`/`TOC`/`SearchOverlay`/
`CodeBlock`/`Callout` components, theme toggle, and search overlay
are adapted from `/ai-agents/webpages/`. Content is MemGC-specific.
