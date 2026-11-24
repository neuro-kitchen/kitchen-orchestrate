---
title: Get started
description: Start orch with Postgres, register a tool, add a pipeline, watch it run.
---

```bash
podman build -f deploy/Containerfile -t localhost/orch:latest .
podman compose -f deploy/compose.yaml up -d      # Postgres, migrations, the conductor, a worker
alias orch='podman compose -f deploy/compose.yaml exec -T conductor orch'

orch project new demo
orch tool add -- orch demo-tool                  # any tool answering `tool serve`
orch pipeline add demo /data/demo.toml           # wiring checked against the tools
orch runs list --project demo                    # as files arrive in the watched folder
```

The [demo chain lesson](https://github.com/neuro-kitchen/kitchen-orchestrate/tree/main/playground/01_demo_chain)
walks through it: reuse by run key, review flags, a worker stopped mid-run.
