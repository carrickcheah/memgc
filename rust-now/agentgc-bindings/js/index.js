// AgentGC v0.0.1 — TypeScript / JavaScript bindings PLACEHOLDER.
//
// This package reserves the `agentgc` name on npm. The real
// TypeScript bindings ship in M9b; until then, importing this
// module throws so you discover the gap immediately rather than
// at runtime in production.
//
// Today (v0.0.2): the Rust core ships as a Python wheel.
//   uv add agentgc            # macOS, Linux x86_64, Windows
//
// Coming in M9b: native TypeScript bindings via uniffi-rs.
// Subscribe to releases on GitHub if you need a heads-up.
//
//   https://goagentgc.com
//   https://github.com/carrickcheah/agentgc
//   https://pypi.org/project/agentgc/

const MESSAGE = [
  'AgentGC: TypeScript bindings are not shipped yet (M9b).',
  '',
  'For now, use the Python package:',
  '    uv add agentgc            (uv project mode)',
  '    uv pip install agentgc    (one-off in any venv)',
  '',
  'Or drive the Rust crate directly:',
  '    cargo add agentgc-core --git https://github.com/carrickcheah/agentgc',
  '',
  'Follow https://github.com/carrickcheah/agentgc for the TypeScript release.',
].join('\n');

class AgentGCBindingsNotShipped extends Error {
  constructor() {
    super(MESSAGE);
    this.name = 'AgentGCBindingsNotShipped';
  }
}

throw new AgentGCBindingsNotShipped();
