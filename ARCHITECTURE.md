# Architecture

Every neuro-kitchen project has the same shape. This shape comes from what dsp-kitchen and lucem
learned building the same kind of tool twice. This file explains the shape. `kitchen.toml` states
it as data, and `cargo xtask check-layers` checks it on every pull request.

## Two tiers

| Tier | Where | What |
|---|---|---|
| Shared infrastructure | [`neuro-kitchen/kitchen`](https://github.com/neuro-kitchen/kitchen), published crates | `kitchen-artifacts` (artifact kinds, content identity, provenance, run keys: branch `feat/artifacts`), `kitchen-tool` (the tool protocol: describe, validate, run: branch `feat/tool`), `kitchen-ui` + `kitchen-shell` (the app's widgets and frame), `kitchen-net` (a server's authority and pairing: branch `feat/network`) |
| The project | this repository | the model, the store, the database, pipelines, the conductor and the worker, the front ends |

A fix to infrastructure is made once, in kitchen, and every project picks it up with a version
bump. What every tool and orch must agree on (kinds, identity, provenance, the protocol) lives
there, so a tool never depends on orch, and orch never on a tool.

## Layers

Lowest first. A crate depends only on crates in its own layer or below.

```
tools          xtask
frontends      orch-cli  orch-app  orch-app-web  orch-py (+ orch-py-core, orch-py-runner)
plugins        orch-app-runner
frontend-core  orch-app-core  orch-mcp
facade         orch
domain         orch-runner
engine         orch-pipeline  orch-session
library        orch-store  orch-db  orch-watch
core           orch-core
```

### What each layer owns

- **core**: the model: projects, tools, artifacts, chains, runs, review flags, as data (serde).
  Kinds, identity and provenance come from kitchen-artifacts, the tool protocol from kitchen-tool;
  both are re-exported. `init()`.
- **library**: where artifacts live (`orch-store`), what is known about them and what is running
  (`orch-db`, the only crate that speaks SQL), and folders watched for new data (`orch-watch`).
- **engine**: pipelines (`orch-pipeline`: the spec, its validation against tool descriptions, the
  planner, which is pure) and the session document front ends edit.
- **domain**: `orch-runner`, where orch does its work: the conductor and the worker. Front ends
  reach it only through its commands (`orch conduct`, `orch worker`); the app shows what it
  records.
- **facade**: `orch` re-exports the model, pipelines and sessions for users (`orch::pipeline::…`).
  It leaves out the database, so the Python package does not link Postgres.
- **frontend-core**: `orch-app-core` is the app without a domain (`AppPlugin`); `orch-mcp` holds
  the agents' tools.
- **frontends**: programs and extension modules. Each one calls `orch_core::init()` first and holds
  no logic of its own beyond argument parsing and presentation.

## How a chain runs

```
instrument writes  /data/incoming/rec.ap.bin
        │  orch-watch: unchanged for stable_secs
        ▼
conductor  ingest: identify (sha256), record as external (size, mtime)       artifacts
           open_chain(project, pipeline, artifact)   (unique: never twice)  chains
           advance: planner → ready steps → run key → enqueue or reuse       runs (queued | reused)
        │  NOTIFY orch_runs
        ▼
worker     claim (SKIP LOCKED, lease) → start the tool (kitchen-tool) → run into staging
           heartbeat while it runs
           identify outputs → commit to the store (rename) → provenance → seal
           finish: outputs + review flags + succeeded, one transaction        run_outputs
        │  NOTIFY orch_runs (succeeded)
        ▼
conductor  advance: the next steps, from the outputs … until done or failed
```

- **Idempotent.** A chain per (pipeline, artifact), one live run per step, artifacts by content:
  repeating any step of the conductor changes nothing, so several conductors may run.
- **Reuse.** A run key hashes the tool, version, image, operation, recipe, params and inputs by id.
  A succeeded run with the same key gives its outputs instead of running again.
- **Failure.** A worker that dies stops renewing its lease; the conductor's sweep queues the run
  again. A tool that crashes is retried after a pause; a tool that refuses is not.
- **Immutability.** The store's artifacts are named by content and read-only. External data is not
  copied; a run refuses an input whose size or modification time changed since it was recorded.

### Folders are not layers

Folders group crates by what they are: `crates/` holds the core and the library, and
`third_party/` holds every upstream crate. Layers are what may depend on what. `kitchen.toml`
holds both mappings.

## Rules (checked)

`cargo xtask check-layers` fails on any of these:

1. **Every crate is placed.** A new crate goes into a layer in `kitchen.toml`, or under
   `[rules] isolated`.
2. **No upward dependencies.** Dev-dependencies are exempt, so a test may drive the pipeline.
3. **No forbidden dependencies.** Polars only comes in through `kitchen-table`, so the whole
   workspace has one feature set and one version. sqlx only in `orch-db`, so another database
   (an embedded one for a laptop) can come behind the same calls.
4. **Isolated licences.** A crate under another licence (`third_party/`) may only be a dependency
   of the crates listed for it, which are separate programs that front ends run and never link.
   Every other crate carries the project licence.

`deny.toml` adds:
- no crate with a known vulnerability
- only allowed licences
- crates.io as the only source
- one `gpui-kit` and one `wgpu` in the build

## Contracts

What outlives the code that writes it: **the pipeline spec**, **the session document**, **the
database** and **provenance records**. The database has its migrations (`crates/orch-db/migrations`,
applied in order by `orch db migrate`, never edited once released); provenance is versioned in
kitchen-artifacts. The two documents each have:

- a `SCHEMA_VERSION` constant, written into every file;
- a `migrate.rs` that brings any older version up to the current one, one step at a time, with a
  test per step on a fixture of the old version;
- a JSON Schema generated from the types (`schemars`) and committed under `docs/public/schemas/`.
  A test fails when the committed schema is stale, so a change to the format is always visible in
  review.

## Conventions

These are the lessons both projects learned:
- **One build.** Everything uses `--profile validate`. Build and test only through
  `cargo xtask build` / `cargo xtask test`. Narrow tests by name (`cargo xtask test -- <module>::`),
  never with `-p`: a package subset resolves features differently and rebuilds.
- **Pure where it can be.** The planner, validation and the store are tested without a database;
  the SQL is the thin part.
- **One concept per module.**
- **Every tunable value is a setting with a visible default:** a config field, or a Python keyword
  with its default in the signature. Never a constant buried in a function.
- **Commit messages:** `type(scope): summary` (`feat`, `fix`, `perf`, `docs`, `test`, `ci`,
  `refactor`, `chore`). The body says what changed and how it was checked.

## Licences

The project is MIT OR Apache-2.0. Upstream code ported into the project lives in
`third_party/<upstream>` under that upstream's licence:

- One crate per upstream project, even if that means a copy.
- The module docs and the crate's `NOTICE.md` name the source (file, version).
- A GPL crate is reached only through a separate program in `plugins/cli/`. The front ends run it
  as a process and never link it. `cargo tree -i <crate>` must show only that program, and
  `check-layers` enforces this.
