# orch (Python)

The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance, from Python.

```python
import numpy as np
import orch
y = orch.ops.scale(np.arange(8.0), factor=0.5, offset=-1.0)
```

Development: `uv run --project ../.. maturin develop --profile validate` here, then
`uv run pytest bindings/python/tests` at the repository root.
