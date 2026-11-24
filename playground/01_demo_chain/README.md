# 01 · A chain with the demo tool

orch running on its own: Postgres, the conductor and a worker in containers, the demo tool that
comes with `orch`, a folder watched for new files.

## Start

```bash
podman build -f deploy/Containerfile -t localhost/orch:latest .
ORCH_DATA=$PWD/playground/01_demo_chain/data podman compose -f deploy/compose.yaml up -d
alias orch='podman compose -f deploy/compose.yaml exec -T conductor orch'
```

## Set up a project

```bash
mkdir -p playground/01_demo_chain/data/incoming
cp playground/01_demo_chain/demo.toml playground/01_demo_chain/data/
orch project new demo
orch tool add -- orch demo-tool          # starts it once, keeps its description
orch tool list                           # orch-demo fingerprint(data: raw/*|zarr/*|…) -> summary: table/csv
orch pipeline add demo /data/demo.toml   # checked: note's input takes table/csv, fingerprint gives it
```

## Drop a file

```bash
head -c 1000000 /dev/urandom > playground/01_demo_chain/data/incoming/rec1.bin
orch runs list --project demo            # fingerprint, then note: queued → running → succeeded
orch chains demo                         # one chain: open, then done
orch artifacts demo                      # the file (external), the table and the note (in the store)
```

The note and the table are in the store, read-only, each beside its provenance record
(`note.md.provenance.json`): the tool, its version, the recipe, the inputs by content id.

## What to try

- **Copy the same file under another name.** It is identified, found to be the same bytes, and no
  chain starts: a pipeline runs once per content.
- **Change the note's title** in `demo.toml` and `orch pipeline add demo /data/demo.toml` again,
  then drop a new file: `fingerprint` and `note` both run. Drop a file whose bytes were seen in
  another project: its runs are *reused* by run key, nothing runs.
- **Drop an empty file** (`touch .../incoming/empty.bin`): `orch review list` shows the demo tool's
  flag.
- **Stop the worker mid-run** (`podman compose ... stop worker`), start it again: the run is taken
  back when its lease passes and runs again.

## Stop

```bash
podman compose -f deploy/compose.yaml down        # add -v to drop the database and the store
```
