---
title: Get started
description: Install orch, run a first operation.
---
```bash
pip install orch
orch doctor           # what this build can do: formats, operations
```

```python
import numpy as np
import orch

y = orch.ops.scale(np.arange(8.0), factor=0.5, offset=-1.0)
```
