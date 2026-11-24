---
title: Documents and schemas
description: The pipeline spec and the session document, their versions and JSON Schemas.
---

Two documents outlive the code that writes them, so both are versioned (`schema_version`) and
older files are migrated when they are opened:

| Document | Read by | Schema |
|---|---|---|
| Pipeline spec (`.toml`, `.json`) | `orch run`, `orch.pipeline`, the app, agents | [pipeline.schema.json](/kitchen-orchestrate/schemas/pipeline.schema.json) |
| Session (`.json`) | the app, `orch session`, agents (MCP) | [session.schema.json](/kitchen-orchestrate/schemas/session.schema.json) |

`orch spec --schema` prints the pipeline spec's schema for the version you have installed.
