# kitchen-orchestrate

The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance.

Data arrives (a recording in an instrument's folder). orch notices it, runs a pipeline of tools on
it (convert to NWB-Zarr, sort spikes, extract tables, make figures: lucem, dspk, neuro-convert,
garnish, any tool that answers the tool protocol), headless, and keeps every output with a record
of what made it. People review the results; nobody starts runs by hand.

Every tool works on its own. orch only connects them, by the kinds of artifacts they read and
write (`raw/spikeglx` → `zarr/nwb` → `zarr/sorting` → `table/parquet`): it never knows what a spike
or a cell is, so a new tool joins by describing itself.

```bash
podman compose -f deploy/compose.yaml up -d                 # Postgres, the conductor, a worker
orch project new mouse-ephys
orch tool add --image ghcr.io/neuro-kitchen/dspk:0.0.14 -- dspk tool serve
orch pipeline add mouse-ephys ephys.toml                    # checked against the tools' ports
orch runs list --project mouse-ephys                        # as files arrive
```

```toml
# ephys.toml
schema_version = 1

[trigger]
kind = "raw/spikeglx"
watch = { folder = "/data/incoming", pattern = "*.ap.bin", stable_secs = 60 }

[[steps]]
id = "convert"
tool = "neuro-convert"
operation = "convert"
inputs = { recording = "trigger" }

[[steps]]
id = "sort"
tool = "dspk"
operation = "sort"
inputs = { recording = "convert.nwb" }
recipe = { threshold = 5.0 }
```

Try it without any tool installed: `deploy/smoke-test.sh` runs a chain with the built-in demo tool,
and [playground/01_demo_chain](playground/01_demo_chain/) walks through it.

## How it works

| Piece | What it does |
|---|---|
| **Projects** | a body of work: its data, pipelines, runs |
| **Tools** | programs answering `describe`, `validate` and `run` on stdin/stdout ([kitchen-tool](https://github.com/neuro-kitchen/kitchen)) |
| **Artifacts** | files and stores (Zarr) by content id; raw data stays where it was written, outputs go to a store that never changes them |
| **Pipelines** | a trigger (a kind, a watched folder) and steps wired port to port |
| **Chains** | one pipeline on one arrived artifact; the same bytes never start it twice |
| **Runs** | one operation on given inputs: queued in Postgres, claimed by a worker with a lease, retried, reused when the same run already succeeded (run keys) |
| **Provenance** | beside every output: the tool, its version and image, the recipe, the inputs by id |

## Layout

| Folder | What |
|---|---|
| `crates/` | the model (`orch-core`), the store (`orch-store`), Postgres (`orch-db`), folder watching (`orch-watch`), `orch` (the library for users) |
| `engine/` | pipelines (spec, validation, planner); the session document front ends edit |
| `runner/` | the conductor and the worker (`orch-runner`), and the demo tool |
| `app/` | the command line, MCP tools for agents, the desktop app and the app in a browser (review: later) |
| `plugins/`, `bindings/python/` | the app's plugin; the Python package |
| `deploy/` | the image, Postgres and the roles in `compose.yaml`, a smoke test |
| `playground/`, `docs/` | lessons, the site |

How the parts depend on each other: [ARCHITECTURE.md](ARCHITECTURE.md). Building and testing:
[CONTRIBUTING.md](CONTRIBUTING.md).

## Status

0.0.1, written and not yet built: the session that wrote it had no build step. Manifests parse,
every Rust file parses and is formatted, the layer rules hold. It builds against kitchen's
`feat/artifacts` and `feat/tool` branches until those crates are published.

## Licence

MIT OR Apache-2.0, at your option. Crates under `third_party/` keep their upstream's licence and are
never linked into the others (see [ARCHITECTURE.md](ARCHITECTURE.md#licences)).
