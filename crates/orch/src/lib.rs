//! The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance.
//!
//! The library in one crate: `orch::core` (the model: projects, artifacts, runs), `orch::pipeline`
//! (pipelines of tools as data) and `orch::session` (the document the app, the CLI and agents
//! edit).

pub use orch_core as core;
pub use orch_pipeline as pipeline;
pub use orch_session as session;

pub use orch_core::init;
