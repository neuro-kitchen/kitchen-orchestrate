---
title: Documents and schemas
description: The pipeline spec, the session document and the database: their versions.
---

Two documents outlive the code that writes them, so both are versioned (`schema_version`) and
older files are migrated when they are opened:

| Document | Read by | Schema |
|---|---|---|
| Pipeline spec (`.toml`, `.json`) | `orch pipeline add`, `orch.pipeline`, the app, agents | [pipeline.schema.json](/kitchen-orchestrate/schemas/pipeline.schema.json) |
| Session (`.json`) | the app, `orch session`, agents (MCP) | [session.schema.json](/kitchen-orchestrate/schemas/session.schema.json) |

`orch spec --schema` prints the pipeline spec's schema for the version you have installed.

The database's schema is versioned by its migrations (`crates/orch-db/migrations`), applied in
order by `orch db migrate`. Provenance records (`<file>.provenance.json`, or
`kitchen-provenance.json` inside a store) carry their own version, defined in kitchen-artifacts.
