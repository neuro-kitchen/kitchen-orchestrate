//! orch runner: where orch does its work. Two loops, each its own process (and container), any
//! number of each, sharing only the database and the store:
//!
//! | Loop | Does | Command |
//! |---|---|---|
//! | [`conductor`] | watches the pipelines' folders, ingests what arrives, starts a chain per new artifact, plans each chain's next runs as runs finish, takes back runs of dead workers | `orch conduct` |
//! | [`worker`] | claims a run, starts its tool headless (kitchen-tool), commits the outputs to the store with their provenance, finishes the run | `orch worker` |
//!
//! [`demo`] is a small tool to try orch with (`orch demo-tool`). [`ingest`] is the conductor's first step, also used by hand (`orch ingest`). The front ends
//! reach this crate only through those commands; the app and agents read what it records.

pub mod conductor;
pub mod demo;
mod error;
pub mod ingest;
pub mod worker;

pub use conductor::{Conductor, ConductorConfig, advance_chain};
pub use error::{RunnerError, RunnerResult};
pub use ingest::{ingest, start_chains};
pub use worker::{Worker, WorkerConfig};
