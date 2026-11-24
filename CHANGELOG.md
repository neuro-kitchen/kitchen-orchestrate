# Changelog

All notable changes, newest first. Versions follow [Semantic Versioning](https://semver.org); in
0.0.x any release may change the API. The crates and the Python package share one version number.

## Unreleased: 0.0.1

### Added

- The model (`orch-core`): projects, registered tools, artifacts (by content id, in the store or
  external), chains, runs, review flags; kitchen-artifacts and kitchen-tool re-exported.
- `orch-store`: a local store that never changes what it holds: staging folders per run, commits
  by content id with one rename, sealed artifacts, external files checked for changes.
- `orch-db`: Postgres. Schema migrations; the queue of runs (`FOR UPDATE SKIP LOCKED`, leases,
  heartbeats, retries with a growing pause, runs of dead workers taken back), reuse by run key,
  one live run per step of a chain, outputs and review flags recorded with the run in one
  transaction, `LISTEN orch_runs` events.
- `orch-watch`: watched folders, entries taken once they stop changing.
- `orch-pipeline`: pipelines of tools (a trigger and steps wired port to port), validated against
  the tools' descriptions by kind, planned run by run.
- `orch-runner`: the conductor (watch, ingest, chains, planning) and the worker (tools headless,
  outputs committed with provenance); a demo tool (`orch demo-tool`).
- `orch`: `db migrate`, `project`, `tool`, `pipeline`, `ingest`, `conduct`, `worker`, `runs`,
  `chains`, `artifacts`, `review`.
- `deploy/`: one image for every role, `compose.yaml` with Postgres, a smoke test running a chain.

### Removed

- From [kitchen-template](https://github.com/neuro-kitchen/kitchen-template) 0.2.0, what only a
  computing project needs: operations, formats, downloads, views, serving data, the browser engine.
