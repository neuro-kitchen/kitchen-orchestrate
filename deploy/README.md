# Deploying orch

One image, every role chosen by its command; Postgres beside it.

| File | What |
|---|---|
| `Containerfile` | the `orch` binary on a slim base, as user `orch`, the store at `/store` |
| `compose.yaml` | Postgres, `orch db migrate` once, `orch conduct`, `orch worker` (scale it) |
| `smoke-test.sh` | builds, starts, and runs a chain with the demo tool end to end |

```bash
podman build -f deploy/Containerfile -t localhost/orch:latest .
podman compose -f deploy/compose.yaml up -d
podman compose -f deploy/compose.yaml exec conductor orch project new mouse-ephys
```

## Tools in containers

A worker starts each tool as a command (`orch tool add -- <command>`). In the compose setup that
command runs inside the worker's container, so the tools must be there: build a worker image
`FROM localhost/orch` that adds them (`dspk`, `lucem`, `garnish`, each answering `tool serve`).
Running every tool in its own container from the worker (podman's socket, or a remote runner) is
for a later version; the run's provenance already records the tool's image (`--image`).

## Data

- `/data` (`ORCH_DATA`, default `deploy/data`): where instruments write and pipelines watch.
  External data stays there and is not copied; orch notices when a file it recorded changes.
- `/store` (a volume): committed artifacts, read-only, by content id, and the runs' staging
  folders. Keep it on one file system: a commit is a rename.
- Postgres (a volume): what orch knows. Back it up with the store; neither is complete alone.

Set `POSTGRES_PASSWORD` in `deploy/.env` for anything beyond a try on one machine; Postgres is not
published on a host port.
