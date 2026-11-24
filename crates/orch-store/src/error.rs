use std::path::{Path, PathBuf};

use orch_core::CoreError;
use orch_core::artifacts::ArtifactError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Artifact(#[from] ArtifactError),
    #[error("{}: {message}", path.display())]
    Io { path: PathBuf, message: String },
    /// An external artifact is not what was identified: written to, replaced or removed since.
    #[error("{}: changed since it was identified ({what}); add it again as a new artifact", path.display())]
    Changed { path: PathBuf, what: String },
    /// A path a run gave that is not in its staging folder.
    #[error("{}: not in the run's staging folder", path.display())]
    Outside { path: PathBuf },
    #[error("{0}")]
    Invalid(String),
}

impl StoreError {
    pub(crate) fn io(path: &Path, e: std::io::Error) -> Self {
        Self::Io { path: path.to_path_buf(), message: e.to_string() }
    }
}

pub type StoreResult<T> = Result<T, StoreError>;
