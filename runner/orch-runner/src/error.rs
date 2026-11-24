use orch_core::CoreError;
use orch_core::artifacts::ArtifactError;
use orch_db::DbError;
use orch_pipeline::PipelineError;
use orch_store::StoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RunnerError {
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Pipeline(#[from] PipelineError),
    #[error(transparent)]
    Artifact(#[from] ArtifactError),
    /// The tool refused, failed, or broke the protocol.
    #[error("{0}")]
    Tool(String),
    /// A blocking task (hashing, the tool) did not come back.
    #[error("background task: {0}")]
    Task(String),
}

impl From<tokio::task::JoinError> for RunnerError {
    fn from(e: tokio::task::JoinError) -> Self {
        Self::Task(e.to_string())
    }
}

pub type RunnerResult<T> = Result<T, RunnerError>;
