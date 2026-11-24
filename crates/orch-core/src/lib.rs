//! Core types of orch: the model every other crate shares.
//!
//! - [`model`]: projects, registered tools, artifacts, chains and runs, as the database keeps them
//!   and every front end shows them.
//! - [`CoreError`] / [`CoreResult`]: the error every crate's own error wraps.
//! - [`init`]: called first by every front end (CLI, app, Python module).
//!
//! What a tool reads and writes, and how it is driven, comes from kitchen: artifact kinds,
//! identity, provenance and run keys from `kitchen-artifacts` (re-exported as [`artifacts`]), the
//! tool protocol from `kitchen-tool` (re-exported as [`tool`]). orch never knows what a spike or a
//! cell is: it connects tools by the kinds they declare.
//!
//! Keep it small: a concept belongs here only when every layer above needs it. Where artifacts
//! live goes to `orch-store`, what is known about them to `orch-db` (ARCHITECTURE.md).

mod error;
pub mod model;

pub use error::{CoreError, CoreResult};
pub use kitchen_artifacts as artifacts;
pub use kitchen_tool as tool;
pub use model::{
    ArtifactRecord, ChainRecord, ChainState, Location, Origin, Project, ReviewFlagRecord, RunInputRef, RunRecord,
    RunState, ToolCommand, ToolEntry, check_name, now_unix,
};

/// The prefix of orch's environment variables (`ORCH_*`).
pub const ENV_PREFIX: &str = "ORCH";

/// Start-up of every front end, before anything else: what the whole program needs set up once.
/// Nothing yet; front ends call it so adding something later reaches all of them.
pub fn init() {}
