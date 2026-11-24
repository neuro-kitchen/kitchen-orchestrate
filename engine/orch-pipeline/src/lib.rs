//! orch pipelines: chains of tools as data. A [`PipelineSpec`] names what starts a chain (an
//! artifact kind, and a folder to watch) and its steps (an operation of a registered tool each,
//! wired port to port); it is versioned like every document that outlives its code
//! (ARCHITECTURE.md, Contracts).
//!
//! - [`spec`]: the format, and the order steps run in.
//! - [`validate`]: the wiring checked against the tools' descriptions (kinds and ports).
//! - [`plan`]: given what a chain has done so far, the runs to start next. Pure: the conductor
//!   (orch-runner) reads the chain from the database and enqueues what this returns.

mod error;
pub mod plan;
pub mod spec;
pub mod validate;

pub use error::{PipelineError, PipelineResult};
pub use plan::{Advance, ChainOutcome, Output, Planned, StepStatus, advance};
pub use spec::{PipelineSpec, SCHEMA_VERSION, Source, Sources, Step, TRIGGER, Trigger, Watch};
pub use validate::validate;

/// The JSON Schema of [`PipelineSpec`] (`orch spec --schema`; committed under docs/public/schemas).
pub fn spec_schema() -> schemars::Schema {
    schemars::schema_for!(PipelineSpec)
}

/// A spec from its JSON (as the database keeps it).
pub fn from_json(value: &serde_json::Value) -> PipelineResult<PipelineSpec> {
    serde_json::from_value(value.clone()).map_err(|e| PipelineError::Invalid(format!("not a pipeline spec: {e}")))
}
