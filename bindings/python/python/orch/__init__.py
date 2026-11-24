"""orch: The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance.

Modules mirror the Rust crates: ``orch.ops`` runs operations, ``orch.pipeline`` checks pipelines
described as data (JSON / TOML), ``orch.runner`` is the domain.
"""

import sys

from orch import _native
from orch._native import __version__

# The extension's submodules, importable as `orch.runtime` and `from orch.ops import scale`
for _name in ("runtime", "ops", "pipeline", "runner"):
    if hasattr(_native, _name):
        _module = getattr(_native, _name)
        sys.modules[f"{__name__}.{_name}"] = _module
        globals()[_name] = _module

__all__ = ["__version__", "ops", "pipeline"]
