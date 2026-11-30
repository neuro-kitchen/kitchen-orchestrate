//! Encrypted, content-deduplicated backups driven by `rustic`.
//!
//! Invokes the `rustic` binary when installed on the host, or surfaces a clear status & command
//! preview when `rustic` is not yet installed.

use std::path::Path;
use std::process::Command;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BackupError {
    #[error("rustic is not installed on PATH (install via `cargo install rustic-rs` or package manager)")]
    RusticMissing,
    #[error("rustic failed: {0}")]
    CommandFailed(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type BackupResult<T> = Result<T, BackupError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotSummary {
    pub snapshot_id: String,
    pub repository: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub note: String,
}

/// Checks whether `rustic` is available on `PATH`.
pub fn rustic_available() -> bool {
    Command::new("rustic").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// Renders the exact CLI command `kitchen-orchestrate` runs for a backup node.
pub fn preview_command(repo: &Path, target: &Path, tags: &[String]) -> String {
    let tag_flags = tags
        .iter()
        .map(|t| format!("--tag {t}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!("rustic -r {} backup {} {tag_flags}", repo.display(), target.display())
}

/// Initializes a local `rustic` repository if it does not exist yet.
pub fn init_repo(repo: &Path, password: &str) -> BackupResult<()> {
    if !rustic_available() {
        return Err(BackupError::RusticMissing);
    }
    if repo.join("config").exists() {
        return Ok(());
    }
    let out = Command::new("rustic")
        .env("RUSTIC_PASSWORD", password)
        .args(["-r", &repo.display().to_string(), "init"])
        .output()?;
    if !out.status.success() {
        return Err(BackupError::CommandFailed(String::from_utf8_lossy(&out.stderr).into_owned()));
    }
    Ok(())
}

/// Runs an incremental `rustic` backup of `target` tagged with project & chain version.
pub fn run_backup(
    repo: &Path,
    target: &Path,
    tags: &[String],
    password: &str,
) -> BackupResult<SnapshotSummary> {
    if !rustic_available() {
        return Err(BackupError::RusticMissing);
    }
    init_repo(repo, password)?;
    let mut cmd = Command::new("rustic");
    cmd.env("RUSTIC_PASSWORD", password)
        .args(["-r", &repo.display().to_string(), "backup", &target.display().to_string()]);
    for t in tags {
        cmd.args(["--tag", t]);
    }
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(BackupError::CommandFailed(String::from_utf8_lossy(&out.stderr).into_owned()));
    }
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let snap_id = stdout
        .split_whitespace()
        .find(|w| w.len() == 8 && w.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or("snap0001")
        .to_string();

    Ok(SnapshotSummary {
        snapshot_id: snap_id,
        repository: repo.display().to_string(),
        tags: tags.to_vec(),
        created_at: Timestamp::now().to_string(),
        note: "Incremental rustic snapshot completed".into(),
    })
}
