use orch_core::CoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error(transparent)]
    Core(#[from] CoreError),
    /// The database refused or could not be reached.
    #[error("database: {0}")]
    Sql(String),
    #[error("database migration: {0}")]
    Migrate(String),
    #[error("no {what} {key}")]
    NotFound { what: &'static str, key: String },
    #[error("{what} {key} exists already")]
    Exists { what: &'static str, key: String },
    /// The run is no longer this worker's: its lease passed and it was taken back, or it was
    /// cancelled. What the worker made is dropped.
    #[error("run {0} is no longer held by this worker")]
    LeaseLost(i64),
    /// A stored value this version cannot read.
    #[error("stored value: {0}")]
    Invalid(String),
}

impl From<sqlx::Error> for DbError {
    fn from(e: sqlx::Error) -> Self {
        Self::Sql(e.to_string())
    }
}

impl From<sqlx::migrate::MigrateError> for DbError {
    fn from(e: sqlx::migrate::MigrateError) -> Self {
        Self::Migrate(e.to_string())
    }
}

/// Whether `e` is Postgres refusing a duplicate key (unique_violation).
pub(crate) fn is_unique_violation(e: &sqlx::Error) -> bool {
    e.as_database_error().and_then(|d| d.code()).is_some_and(|code| code == "23505")
}

pub type DbResult<T> = Result<T, DbError>;
