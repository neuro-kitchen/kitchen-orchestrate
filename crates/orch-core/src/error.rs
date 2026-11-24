use thiserror::Error;

/// The error of orch-core. Every crate's own error type wraps it
/// (`#[error(transparent)] Core(#[from] CoreError)`), so `?` works across the layers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoreError {
    /// A setting or argument that cannot work, said in words a user can act on.
    #[error("{0}")]
    InvalidConfig(String),
    /// A name that cannot be a project's, a pipeline's or a step's.
    #[error("{what} name {name:?}: {why}")]
    InvalidName { what: &'static str, name: String, why: &'static str },
    /// A state stored as text that this version does not know.
    #[error("unknown {what} {value:?}")]
    UnknownState { what: &'static str, value: String },
}

pub type CoreResult<T> = Result<T, CoreError>;
