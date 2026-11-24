//! Core types of orch: what every other crate shares, and nothing domain-specific.
//!
//! - [`Shape`]: the base data's dimensions.
//! - [`CoreError`] / [`CoreResult`]: the error every crate's own error wraps.
//! - [`init`]: called first by every front end (CLI, app, Python module, web worker).
//!
//! Keep it small: a concept belongs here only when every layer above needs it. Domain concepts go
//! to `orch-runner`, where artifacts live to `orch-store` (ARCHITECTURE.md).

mod error;
mod shape;

pub use error::{CoreError, CoreResult};
pub use shape::Shape;

/// The prefix of orch's environment variables (`ORCH_*`).
pub const ENV_PREFIX: &str = "ORCH";

/// Start-up of every front end, before anything else: what the whole program needs set up once.
/// Nothing yet; front ends call it so adding something later reaches all of them.
pub fn init() {}
