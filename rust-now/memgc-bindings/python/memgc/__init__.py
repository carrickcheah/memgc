"""MemGC — stateless memory-compression layer for autonomous AI agents.

The Rust core is loaded as a native extension built by maturin via the
uniffi bindings. This module re-exports the generated symbols so users
can write `from memgc import MemGC` rather than the longer
`from memgc.memgc import MemGC` form.

uniffi-generated names use camelCase-to-snake-case naming and emit the
top-level type as `MemGc` (one capital). We alias to `MemGC` to
keep the public Python API consistent with the Rust crate name.

See https://github.com/carrickcheah/agentgc for documentation.
"""

from .memgc import MemGc as MemGC
from .memgc import AgentError, AgentStateRow, MemoryRow

__all__ = ["AgentError", "MemGC", "AgentStateRow", "MemoryRow"]
__version__ = "0.0.4"
