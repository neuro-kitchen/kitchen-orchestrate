# Contributing to orch

Thanks for helping. Issues are welcome for bugs, for results that differ from their reference, and
for features (the forms ask for what we need to reproduce). For a security problem, see
[SECURITY.md](SECURITY.md) instead.

## Setup

```bash
git clone https://github.com/neuro-kitchen/kitchen-orchestrate && cd kitchen-orchestrate
uv sync                                   # Python development environment
cargo xtask build                         # every crate, --profile validate
cd bindings/python && uv run --project ../.. maturin develop --profile validate && cd ../..
```

## One build

`cargo xtask build` and `cargo xtask test` (short forms: `cargo vb`, `cargo vt`) always use the
same profile and features. Any other combination recompiles the dependencies from scratch. So:

- **Narrow tests by name:** `cargo xtask test -- plan:: store::`. Never use `-p`, which takes
  other features and rebuilds.

## Tests

- The planner, validation, the store, the watcher and the demo tool are tested without a database
  (`cargo xtask test`).
- What touches Postgres is checked end to end by `deploy/smoke-test.sh`: a chain with the demo
  tool, in containers.

## Code

- Follow [ARCHITECTURE.md](ARCHITECTURE.md): layers, contracts, conventions.
  `cargo xtask check-layers` must pass.
- Match the surrounding code: naming, comment density, module layout.
- Commit messages: `type(scope): summary`. The body says what changed and how it was checked.

## Working on kitchen at the same time

The shared crates come from crates.io, except `kitchen-artifacts` and `kitchen-tool`, which are
not published yet (kitchen branches `feat/artifacts` and `feat/tool`). Build against a kitchen
checkout: put a `.cargo/config.toml` in the folder that holds both checkouts. Cargo reads it from
parent folders, so this repository's own committed config stays untouched:

```toml
[patch.crates-io]
kitchen-artifacts = { path = "kitchen/crates/kitchen-artifacts" }
kitchen-tool = { path = "kitchen/crates/kitchen-tool" }
kitchen-ui = { path = "kitchen/crates/kitchen-ui" }
kitchen-shell = { path = "kitchen/crates/kitchen-shell" }
```

## Licences

orch is MIT OR Apache-2.0. Code ported from another project lives in `third_party/` under its
upstream's licence (see [ARCHITECTURE.md](ARCHITECTURE.md#licences)). By contributing, you agree
that your contribution is licensed the same way as the code it changes.
