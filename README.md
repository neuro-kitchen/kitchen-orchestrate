# kitchen-orchestrate

The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance.
One engine behind a Rust library, a Python package, a command line, a desktop app, a browser viewer
and tools for agents (MCP).

```bash
pip install orch            # Python
cargo add orch              # Rust
orch doctor                 # what this build can do: formats, operations
```

```python
import orch
print(orch.ops.scale([1.0, 2.0], factor=2.0))
```

## Layout

| Folder | What |
|---|---|
| `crates/` | the library: `orch-core` (types, errors), `orch-ops` (operations), `orch-io` (formats), `orch` (all of them) |
| `engine/` | the pipeline engine, the session document, the engine in a browser worker |
| `runner/` | the domain |
| `third_party/` | upstream code under its own licence, one crate per upstream |
| `hub/`, `serve/` | downloads; network sessions and views |
| `app/` | the command line, MCP tools, the desktop app, the app in a browser |
| `plugins/` | the domain inside the app; separate programs the CLI runs |
| `bindings/python/` | the Python package |
| `playground/`, `benchmarks/`, `docs/`, `deploy/` | examples, timings, the site, the server container |

How the parts depend on each other, and the rules that keep them that way:
[ARCHITECTURE.md](ARCHITECTURE.md). How to build and test: [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

MIT OR Apache-2.0, at your option. Crates under `third_party/` keep their upstream's licence and are
never linked into the others (see [ARCHITECTURE.md](ARCHITECTURE.md#licences)).
