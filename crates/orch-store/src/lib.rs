//! Where orch keeps artifacts. A local folder (S3 comes later, behind the same calls):
//!
//! ```text
//! <root>/
//!   artifacts/<2 hex>/<64 hex>/<name>   committed: by content id, never changed, read-only
//!   staging/run-<id>-<attempt>/         a run's output folder while its tool writes
//! ```
//!
//! A tool writes into its run's staging folder ([`Store::staging`]); the worker identifies each
//! output and commits it ([`Store::commit`]): one rename into place, so a reader sees an artifact
//! whole or not at all, and the same bytes committed twice are kept once. After the provenance
//! record is written beside it, [`Store::seal`] makes it read-only.
//!
//! External artifacts (raw data where an instrument wrote it) are not copied. orch records their
//! size and modification time when it identifies them, and [`Store::path`] refuses one that
//! changed since.

mod error;

use std::path::{Path, PathBuf};

use orch_core::Location;
use orch_core::artifacts::ArtifactId;

pub use error::{StoreError, StoreResult};

const ARTIFACTS: &str = "artifacts";
const STAGING: &str = "staging";

/// A committed artifact's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Committed {
    /// What the record keeps: `Location::Store`.
    pub location: Location,
    pub path: PathBuf,
    /// False when the store already held these bytes (the staged copy was dropped).
    pub new: bool,
}

/// A local store.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The store at `root`, created when missing.
    pub fn open(root: impl Into<PathBuf>) -> StoreResult<Self> {
        let root = root.into();
        for dir in [ARTIFACTS, STAGING] {
            let path = root.join(dir);
            std::fs::create_dir_all(&path).map_err(|e| StoreError::io(&path, e))?;
        }
        let root = root.canonicalize().map_err(|e| StoreError::io(&root, e))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A fresh, empty output folder for attempt `attempt` of run `run`; what an earlier,
    /// interrupted try of the same attempt left there is removed.
    pub fn staging(&self, run: i64, attempt: i32) -> StoreResult<PathBuf> {
        let path = self.root.join(STAGING).join(format!("run-{run}-{attempt}"));
        if path.exists() {
            make_writable(&path)?;
            std::fs::remove_dir_all(&path).map_err(|e| StoreError::io(&path, e))?;
        }
        std::fs::create_dir_all(&path).map_err(|e| StoreError::io(&path, e))?;
        Ok(path)
    }

    /// Removes a staging folder (after its outputs were committed, or when its run failed).
    pub fn discard(&self, staging: &Path) -> StoreResult<()> {
        self.inside_staging(staging)?;
        if staging.exists() {
            make_writable(staging)?;
            std::fs::remove_dir_all(staging).map_err(|e| StoreError::io(staging, e))?;
        }
        Ok(())
    }

    /// Moves `staged` (a file or a store, inside a staging folder) into the store under `id`, the
    /// identity the worker computed for it. Keeps its file name: tools read the extension.
    pub fn commit(&self, staged: &Path, id: &ArtifactId) -> StoreResult<Committed> {
        let staged = self.inside_staging(staged)?;
        let name = staged.file_name().ok_or_else(|| StoreError::Invalid(format!("{}: no name", staged.display())))?;
        let dir = self.artifact_dir(id)?;
        if let Some(existing) = only_entry(&dir)? {
            remove(&staged)?;
            return self.committed(existing, false);
        }
        let parent = dir.parent().expect("an artifact folder has a parent");
        std::fs::create_dir_all(parent).map_err(|e| StoreError::io(parent, e))?;
        // Into a folder of its own first, then that folder into place: the rename is the commit
        let tmp = parent.join(format!(".{}.{}", hex(id)?, std::process::id()));
        std::fs::create_dir_all(&tmp).map_err(|e| StoreError::io(&tmp, e))?;
        std::fs::rename(&staged, tmp.join(name)).map_err(|e| StoreError::io(&staged, e))?;
        match std::fs::rename(&tmp, &dir) {
            Ok(()) => self.committed(dir.join(name), true),
            // Another worker committed the same bytes meanwhile
            Err(_) if dir.exists() => {
                remove(&tmp)?;
                let existing =
                    only_entry(&dir)?.ok_or_else(|| StoreError::Invalid(format!("{} is empty", dir.display())))?;
                self.committed(existing, false)
            }
            Err(e) => Err(StoreError::io(&dir, e)),
        }
    }

    /// Makes a committed artifact read-only, the store's promise that it never changes.
    pub fn seal(&self, path: &Path) -> StoreResult<()> {
        if !path.starts_with(self.root.join(ARTIFACTS)) {
            return Err(StoreError::Invalid(format!("{}: not a committed artifact", path.display())));
        }
        set_readonly(path, true)
    }

    /// Where to read the artifact at `location`. An external one is checked first: the same size
    /// and modification time as when it was identified.
    pub fn path(&self, location: &Location) -> StoreResult<PathBuf> {
        match location {
            Location::Store { path } => {
                let full = self.root.join(path);
                if !full.exists() {
                    return Err(StoreError::Changed { path: full, what: "missing from the store".into() });
                }
                Ok(full)
            }
            Location::External { path, bytes, mtime_unix } => {
                let (now_bytes, now_mtime) = size_and_mtime(path)?;
                if now_bytes != *bytes || now_mtime != *mtime_unix {
                    return Err(StoreError::Changed {
                        path: path.clone(),
                        what: format!("{bytes} bytes at {mtime_unix}, now {now_bytes} bytes at {now_mtime}"),
                    });
                }
                Ok(path.clone())
            }
        }
    }

    fn artifact_dir(&self, id: &ArtifactId) -> StoreResult<PathBuf> {
        let hex = hex(id)?;
        Ok(self.root.join(ARTIFACTS).join(&hex[..2]).join(hex))
    }

    fn committed(&self, path: PathBuf, new: bool) -> StoreResult<Committed> {
        let relative = path.strip_prefix(&self.root).expect("committed under the root");
        let relative =
            relative.to_str().ok_or_else(|| StoreError::Invalid(format!("{}: not UTF-8", path.display())))?;
        Ok(Committed { location: Location::Store { path: relative.replace('\\', "/") }, path, new })
    }

    /// `path`, resolved, when it is inside the staging area.
    fn inside_staging(&self, path: &Path) -> StoreResult<PathBuf> {
        let resolved = path.canonicalize().map_err(|e| StoreError::io(path, e))?;
        if resolved.starts_with(self.root.join(STAGING)) && resolved != self.root.join(STAGING) {
            Ok(resolved)
        } else {
            Err(StoreError::Outside { path: path.to_path_buf() })
        }
    }
}

/// The size of a file, or the total of a store's files, and the latest modification time in it
/// (seconds since the Unix epoch).
pub fn size_and_mtime(path: &Path) -> StoreResult<(u64, i64)> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| StoreError::io(path, e))?;
    let mtime = unix(&meta, path)?;
    if !meta.is_dir() {
        return Ok((meta.len(), mtime));
    }
    let (mut bytes, mut latest) = (0, mtime);
    let entries = std::fs::read_dir(path).map_err(|e| StoreError::io(path, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| StoreError::io(path, e))?;
        let (b, m) = size_and_mtime(&entry.path())?;
        bytes += b;
        latest = latest.max(m);
    }
    Ok((bytes, latest))
}

fn unix(meta: &std::fs::Metadata, path: &Path) -> StoreResult<i64> {
    let modified = meta.modified().map_err(|e| StoreError::io(path, e))?;
    Ok(modified.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}

/// The hex digest of `id` (`sha256:<hex>`).
fn hex(id: &ArtifactId) -> StoreResult<&str> {
    id.as_str()
        .strip_prefix("sha256:")
        .filter(|h| h.len() == 64)
        .ok_or_else(|| StoreError::Invalid(format!("artifact id {id}: not sha256")))
}

/// The one entry of an artifact folder, when the folder exists.
fn only_entry(dir: &Path) -> StoreResult<Option<PathBuf>> {
    if !dir.exists() {
        return Ok(None);
    }
    let mut entries = std::fs::read_dir(dir).map_err(|e| StoreError::io(dir, e))?;
    match entries.next() {
        Some(entry) => Ok(Some(entry.map_err(|e| StoreError::io(dir, e))?.path())),
        None => Ok(None),
    }
}

fn remove(path: &Path) -> StoreResult<()> {
    make_writable(path)?;
    let result = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    result.map_err(|e| StoreError::io(path, e))
}

fn make_writable(path: &Path) -> StoreResult<()> {
    set_readonly(path, false)
}

/// Sets or clears the read-only bit on `path` and everything under it (symbolic links are left
/// alone: identity refuses them in stores).
fn set_readonly(path: &Path, readonly: bool) -> StoreResult<()> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| StoreError::io(path, e))?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    // A folder is made writable before its entries change, and read-only after
    if meta.is_dir() && !readonly {
        set_permission(path, &meta, false)?;
    }
    if meta.is_dir() {
        let entries = std::fs::read_dir(path).map_err(|e| StoreError::io(path, e))?;
        for entry in entries {
            set_readonly(&entry.map_err(|e| StoreError::io(path, e))?.path(), readonly)?;
        }
    }
    if !meta.is_dir() || readonly {
        set_permission(path, &meta, readonly)?;
    }
    Ok(())
}

fn set_permission(path: &Path, meta: &std::fs::Metadata, readonly: bool) -> StoreResult<()> {
    let mut permissions = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = permissions.mode();
        permissions.set_mode(if readonly { mode & !0o222 } else { mode | 0o200 });
    }
    #[cfg(not(unix))]
    permissions.set_readonly(readonly);
    std::fs::set_permissions(path, permissions).map_err(|e| StoreError::io(path, e))
}

#[cfg(test)]
mod tests {
    use orch_core::artifacts::identify;

    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orch-store-{name}-{}", std::process::id()));
        let _ = make_writable(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn commits_once_by_content_and_seals() {
        let store = Store::open(temp("commit")).unwrap();
        let mut paths = Vec::new();
        for attempt in 0..2 {
            let staging = store.staging(7, attempt).unwrap();
            let file = staging.join("spikes.parquet");
            std::fs::write(&file, b"same bytes").unwrap();
            let id = identify(&file).unwrap().id;
            let committed = store.commit(&file, &id).unwrap();
            assert_eq!(committed.new, attempt == 0);
            assert!(!file.exists(), "the staged copy is gone either way");
            paths.push(committed.path);
            store.discard(&staging).unwrap();
        }
        assert_eq!(paths[0], paths[1]);
        assert!(paths[0].ends_with("spikes.parquet"));
        store.seal(&paths[0]).unwrap();
        assert!(std::fs::metadata(&paths[0]).unwrap().permissions().readonly());
    }

    #[test]
    fn commits_a_store_whole() {
        let store = Store::open(temp("zarr")).unwrap();
        let staging = store.staging(1, 1).unwrap();
        let zarr = staging.join("session.nwb.zarr");
        std::fs::create_dir_all(zarr.join("acquisition")).unwrap();
        std::fs::write(zarr.join("zarr.json"), b"{}").unwrap();
        std::fs::write(zarr.join("acquisition/c0"), b"chunk").unwrap();
        let id = identify(&zarr).unwrap().id;
        let committed = store.commit(&zarr, &id).unwrap();
        store.seal(&committed.path).unwrap();
        assert_eq!(identify(&committed.path).unwrap().id, id);
        let Location::Store { path } = &committed.location else { panic!("a store location") };
        assert!(path.starts_with("artifacts/") && path.ends_with("/session.nwb.zarr"));
        assert_eq!(store.path(&committed.location).unwrap(), committed.path);
    }

    #[test]
    fn refuses_paths_outside_staging_and_changed_external_files() {
        let root = temp("refuse");
        let store = Store::open(&root).unwrap();
        let outside = root.join("elsewhere.bin");
        std::fs::write(&outside, b"raw").unwrap();
        let id = identify(&outside).unwrap().id;
        assert!(matches!(store.commit(&outside, &id), Err(StoreError::Outside { .. })));

        let (bytes, mtime_unix) = size_and_mtime(&outside).unwrap();
        let location = Location::External { path: outside.clone(), bytes, mtime_unix };
        assert_eq!(store.path(&location).unwrap(), outside);
        std::fs::write(&outside, b"raw, and more").unwrap();
        assert!(matches!(store.path(&location), Err(StoreError::Changed { .. })));
    }
}
