//! Embedded SQLite (WAL) catalog database behind a clean [`CatalogStore`] trait (allowing a
//! future `PostgresStore` for shared lab servers without changing domain or UI code).
//!
//! Indexes native files inside `<project>/data/`, tracks editable metadata, runs Data Chores
//! (`batch_rename`, `fill_missing_metadata`), records runs, lineage, chain versions, and
//! human script-hash confirmations.

mod sqlite;

use std::path::Path;

use orchestrate_model::{ChainVersion, DataType, FileRecord, RunState, VolumeStats};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use sqlite::SqliteStore;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("SQLite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Message(String),
}

pub type CatalogResult<T> = Result<T, CatalogError>;

/// One recorded chain or step execution in `.orchestrate/catalog.db`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRow {
    pub id: String,
    pub chain_version: String,
    pub name: String,
    pub executor: String,
    pub state: RunState,
    pub summary: String,
    pub run_key: String,
    pub duration_ms: u64,
    pub created_at: String,
    pub log_path: String,
}

/// One produced artifact with its provenance content hash and chain version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub rel_path: String,
    pub sha256: String,
    pub chain_version: String,
    pub run_id: String,
    pub size_bytes: u64,
    pub rustic_snapshot: Option<String>,
    pub created_at: String,
}

/// One human confirmation of a script op's content hash (spec §5.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptConfirmation {
    pub script_name: String,
    pub sha256: String,
    pub confirmed_by: String,
    pub confirmed_at: String,
}

/// Storage abstraction implemented by [`SqliteStore`] locally (and Postgres on future lab servers).
pub trait CatalogStore: Send + Sync {
    /// Scans `data_dir` on disk, updates the catalog for new/changed files, and validates each file
    /// against `expected_dtypes` and `required_meta`.
    fn sync_data_folder(
        &self,
        data_dir: &Path,
        expected_dtypes: &[DataType],
        required_meta: &[String],
    ) -> CatalogResult<Vec<FileRecord>>;

    fn list_files(&self) -> CatalogResult<Vec<FileRecord>>;

    fn update_file_metadata(
        &self,
        file_id: i64,
        subject: &str,
        genotype: &str,
        session: &str,
    ) -> CatalogResult<()>;

    /// Data Chore: fills empty metadata values (`subject`, `genotype`, or `session`) across files.
    fn fill_missing_metadata(&self, field: &str, value: &str) -> CatalogResult<usize>;

    /// Data Chore: renames files on disk using `{prefix}_{subject}_{index}.{ext}` and updates catalog.
    fn batch_rename_files(&self, data_dir: &Path, prefix: &str) -> CatalogResult<usize>;

    fn record_run(&self, run: &RunRow) -> CatalogResult<()>;
    fn list_runs(&self, limit: usize) -> CatalogResult<Vec<RunRow>>;
    fn has_cached_run_key(&self, run_key: &str) -> CatalogResult<bool>;

    fn record_artifact(&self, art: &ArtifactRow) -> CatalogResult<()>;
    fn list_artifacts(&self) -> CatalogResult<Vec<ArtifactRow>>;
    fn tag_artifacts_snapshot(&self, snapshot_id: &str) -> CatalogResult<usize>;

    fn record_chain_version(&self, ver: &ChainVersion) -> CatalogResult<()>;
    fn list_chain_versions(&self) -> CatalogResult<Vec<ChainVersion>>;

    fn confirm_script(&self, script_name: &str, sha256: &str, by: &str) -> CatalogResult<()>;
    fn is_script_confirmed(&self, script_name: &str, sha256: &str) -> CatalogResult<bool>;

    fn compute_volume_stats(&self, data_dir: &Path, store_dir: &Path, outputs_dir: &Path) -> VolumeStats;
}
