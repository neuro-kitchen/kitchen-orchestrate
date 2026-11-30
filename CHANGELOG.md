# Changelog

All notable changes to `kitchen-orchestrate` will be documented in this file.

## [0.0.1] - Unreleased

### Added
- Clean layered workspace on `kitchen` (`versions/v0.0.11`) and `kitchen-compute` (`v0.0.1`) with `Palette::AMBER`.
- `orchestrate-model`: Project manifest (`project.toml`), folder scaffolding (`data/`, `outputs/`, `scripts/`, `.orchestrate/`), versioned chains, triggers, executors (`Local`, `Docker`, `Kiri`, `Slurm + Apptainer`, `AWS Batch`), and installed-apps discovery config.
- `orchestrate-catalog`: `CatalogStore` trait + embedded SQLite (WAL) backend indexing native files on disk, editable metadata, next-node datatype validation, Data Chores (`batch_rename`, `fill_missing_metadata`), run history, and provenance lineage.
- `orchestrate-dataops`: Polars multi-file cohort operations (`merge_parquet`, `join_metadata`, `drop_nulls`, `fill_null_median`, `filter`, versioned `export_json`).
- `orchestrate-backup`: `rustic` encrypted deduplicated snapshot integration.
- `orchestrate-executors`, `orchestrate-scheduler`, `orchestrate-runtime`: Pluggable container/local/HPC executors, step fusion, `run_key` cache reuse, GPU lease queue, folder watch & cron triggers, and local app detection.
- `orchestrate-viewmodels`, `orchestrate-views`, `orchestrate-app`, `orchestrate-cli`: Kiri-inspired Container & Project Volume Manager, merged Workflow studio (`kitchen-pipeline::PipelineWorkspace`), Data Explorer (`TableView`), Artifacts, and CLI.
