# orch (Python)

The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance,
from Python. In 0.0.1 the package checks pipeline specs; the records orch keeps (runs, chains,
artifacts) come with the review app.

```python
import json
import orch

spec = json.load(open("ephys.json"))
orch.pipeline.order(json.dumps(spec))     # ["convert", "sort"], or ValueError with the reason
```

Development: `uv run --project ../.. maturin develop --profile validate` here, then
`uv run pytest bindings/python/tests` at the repository root.
