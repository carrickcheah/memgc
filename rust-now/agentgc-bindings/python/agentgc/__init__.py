"""AgentGC — stateless memory-compression layer for autonomous AI agents.

The Rust core is loaded as a native extension built by maturin via the
uniffi bindings. This module re-exports the generated symbols so users
can write `from agentgc import AgentGC` rather than the longer
`from agentgc.agentgc import AgentGC` form.

uniffi-generated names use camelCase-to-snake-case naming and emit the
top-level type as `AgentGc` (one capital). We alias to `AgentGC` to
keep the public Python API consistent with the Rust crate name.

See https://github.com/carrickcheah/agentgc for documentation.
"""

from .agentgc import AgentGc as AgentGC
from .agentgc import AgentError, AgentStateRow, MemoryRow

__all__ = ["AgentError", "AgentGC", "AgentStateRow", "MemoryRow"]
__version__ = "0.0.1"
