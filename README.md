# kitchen-orchestrate

The **neuro-kitchen** lab orchestrator, project volume manager, and container manager — built on [`kitchen`](https://github.com/neuro-kitchen/kitchen) (`versions/v0.0.11`) with the **Amber** (`Palette::AMBER`) design language.

## What it does
- **Projects as Volumes**: Create a project folder (`data/`, `outputs/`, `scripts/`, `.orchestrate/`), drop raw recordings/slides/tables into `data/`, and track raw vs. derived file counts, metadata health, and disk usage.
- **Data Explorer (SQLite Catalog over Native Files)**: Keeps multi-GB binary data untouched on disk while indexing paths, datatypes, hashes, and editable metadata (`subject`, `genotype`, tags) in `.orchestrate/catalog.db`. Includes **Data Chores** (`batch_rename`, `fill_missing_metadata`) and dynamic **`Open with`** detection for locally installed neuro-kitchen apps (`dsp-kitchen`, `lucem`, `garnish`, `neuro-convert`).
- **Merged Workflow Studio**: Combines Review, Runs, and versioned Cross-App Chains (`neuro-convert` → `dsp-kitchen` / `lucem` → **Polars Data Ops** → `garnish` plots & JSON → **`rustic` backup**), with double-click navigation into `Data Explorer` and inner `Pipeline` views.
- **Container & Image Manager (Kiri / Docker / Local / Slurm + Apptainer / AWS)**: Manages small per-app OCI containers grouped by project stack, with warm worker pools, GPU leases, content-addressed `run_key` cache reuse, folder-watch triggers, and cron schedules.

## Architecture
- `lib/`: `orchestrate-model`, `orchestrate-catalog` (SQLite), `orchestrate-dataops` (Polars), `orchestrate-backup` (`rustic`)
- `domain/`: `orchestrate-executors`, `orchestrate-scheduler`, `orchestrate-runtime`
- `app/`: `orchestrate-viewmodels`, `orchestrate-views` (GPUI on `kitchen-shell`), `orchestrate-app`, `orchestrate-cli`

Licence: MIT OR Apache-2.0.
