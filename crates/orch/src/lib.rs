//! The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance.
//!
//! The library in one crate: `orch::core` (types, errors, the compute layer), `orch::ops`
//! (operations), `orch::io` (formats), `orch::pipeline` (graphs of operations as data) and
//! `orch::session` (the document the app, the CLI and agents edit).
//!
//! ```no_run
//! orch::init();
//! let scaled = orch::ops::scale::scale(&[1.0f32, 2.0], orch::ops::scale::Scale { factor: 2.0, offset: 0.0 });
//! assert_eq!(scaled, [2.0, 4.0]);
//! ```

pub use orch_core as core;
pub use orch_io as io;
pub use orch_ops as ops;
pub use orch_pipeline as pipeline;
pub use orch_session as session;

pub use orch_core::init;
