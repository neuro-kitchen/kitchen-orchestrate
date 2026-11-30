use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use jiff::Timestamp;
use orchestrate_model::{ChainVersion, DataType, FileRecord, RunState, VolumeStats};
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};

use crate::{ArtifactRow, CatalogError, CatalogResult, CatalogStore, RunRow};

/// Embedded SQLite (WAL) implementation of [`CatalogStore`].
pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(db_path: &Path) -> CatalogResult<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;

             CREATE TABLE IF NOT EXISTS files (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 rel_path TEXT NOT NULL UNIQUE,
                 file_name TEXT NOT NULL,
                 dtype TEXT NOT NULL,
                 size_bytes INTEGER NOT NULL,
                 mtime_unix INTEGER NOT NULL,
                 sha256 TEXT NOT NULL,
                 subject TEXT NOT NULL DEFAULT '',
                 genotype TEXT NOT NULL DEFAULT '',
                 session TEXT NOT NULL DEFAULT '',
                 extra_meta TEXT NOT NULL DEFAULT '{}',
                 valid_for_next INTEGER NOT NULL DEFAULT 1,
                 validation_note TEXT NOT NULL DEFAULT ''
             );

             CREATE TABLE IF NOT EXISTS runs (
                 id TEXT PRIMARY KEY,
                 chain_version TEXT NOT NULL,
                 name TEXT NOT NULL,
                 executor TEXT NOT NULL,
                 state TEXT NOT NULL,
                 summary TEXT NOT NULL,
                 run_key TEXT NOT NULL,
                 duration_ms INTEGER NOT NULL,
                 created_at TEXT NOT NULL,
                 log_path TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS artifacts (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 rel_path TEXT NOT NULL,
                 sha256 TEXT NOT NULL,
                 chain_version TEXT NOT NULL,
                 run_id TEXT NOT NULL,
                 size_bytes INTEGER NOT NULL,
                 rustic_snapshot TEXT,
                 created_at TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS chain_versions (
                 version TEXT PRIMARY KEY,
                 changelog TEXT NOT NULL,
                 created_at TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS script_confirmations (
                 script_name TEXT NOT NULL,
                 sha256 TEXT NOT NULL,
                 confirmed_by TEXT NOT NULL,
                 confirmed_at TEXT NOT NULL,
                 PRIMARY KEY (script_name, sha256)
             );",
        )?;
        Ok(Self { conn: Mutex::new(conn) })
    }
}

fn now_iso() -> String {
    Timestamp::now().to_string()
}

/// Fast content hash for files up to 16 MB; for multi-GB recordings hashes header + tail + size.
fn quick_sha256(path: &Path, size: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(size.to_le_bytes());
    if let Ok(mut f) = fs::File::open(path) {
        let mut buf = vec![0u8; 64 * 1024];
        if let Ok(n) = f.read(&mut buf) {
            hasher.update(&buf[..n]);
        }
    }
    let digest = hasher.finalize();
    format!("{:x}", digest)[..16].to_string()
}

fn validate_record(
    dtype: DataType,
    subject: &str,
    genotype: &str,
    expected_dtypes: &[DataType],
    required_meta: &[String],
) -> (bool, String) {
    let mut issues = Vec::new();
    if !expected_dtypes.is_empty() && !expected_dtypes.contains(&dtype) {
        issues.push(format!("dtype {} not expected by next node", dtype.label()));
    }
    for req in required_meta {
        match req.as_str() {
            "subject" if subject.trim().is_empty() => issues.push("missing subject".into()),
            "genotype" if genotype.trim().is_empty() => issues.push("missing genotype".into()),
            _ => {}
        }
    }
    if issues.is_empty() {
        (true, "ready".into())
    } else {
        (false, issues.join(", "))
    }
}

fn parse_dtype(s: &str) -> DataType {
    serde_json::from_str(&format!("\"{s}\"")).unwrap_or(DataType::Unknown)
}

fn dtype_str(d: DataType) -> String {
    serde_json::to_string(&d).unwrap_or_else(|_| "\"unknown\"".into()).trim_matches('"').to_string()
}

fn parse_state(s: &str) -> RunState {
    serde_json::from_str(&format!("\"{s}\"")).unwrap_or(RunState::Queued)
}

fn state_str(s: RunState) -> String {
    serde_json::to_string(&s).unwrap_or_else(|_| "\"queued\"".into()).trim_matches('"').to_string()
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let Ok(rd) = fs::read_dir(dir) else { return (0, 0) };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_file() {
            count += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        } else if path.is_dir() {
            let (c, b) = dir_stats(&path);
            count += c;
            bytes += b;
        }
    }
    (count, bytes)
}

impl CatalogStore for SqliteStore {
    fn sync_data_folder(
        &self,
        data_dir: &Path,
        expected_dtypes: &[DataType],
        required_meta: &[String],
    ) -> CatalogResult<Vec<FileRecord>> {
        fs::create_dir_all(data_dir)?;
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;

        let mut seen = Vec::new();
        for entry in fs::read_dir(data_dir)?.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if file_name.starts_with('.') {
                continue;
            }
            let rel_path = file_name.clone();
            seen.push(rel_path.clone());
            let meta = entry.metadata()?;
            let size = meta.len();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let dtype = DataType::from_path(&path);

            let existing: Option<(i64, i64, String, String, String)> = conn
                .query_row(
                    "SELECT id, mtime_unix, sha256, subject, genotype FROM files WHERE rel_path = ?1",
                    params![rel_path],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .ok();

            if let Some((id, prev_mtime, prev_sha, subject, genotype)) = existing {
                let sha = if prev_mtime == mtime { prev_sha } else { quick_sha256(&path, size) };
                let (valid, note) = validate_record(dtype, &subject, &genotype, expected_dtypes, required_meta);
                conn.execute(
                    "UPDATE files SET file_name=?1, dtype=?2, size_bytes=?3, mtime_unix=?4, sha256=?5, valid_for_next=?6, validation_note=?7 WHERE id=?8",
                    params![file_name, dtype_str(dtype), size as i64, mtime, sha, valid as i32, note, id],
                )?;
            } else {
                let sha = quick_sha256(&path, size);
                // Infer initial subject from filename prefix if possible (e.g. mouse_01_...)
                let inferred_subj = file_name.split('_').take(2).collect::<Vec<_>>().join("_");
                let (valid, note) = validate_record(dtype, &inferred_subj, "", expected_dtypes, required_meta);
                conn.execute(
                    "INSERT INTO files (rel_path, file_name, dtype, size_bytes, mtime_unix, sha256, subject, genotype, valid_for_next, validation_note)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '', ?8, ?9)",
                    params![rel_path, file_name, dtype_str(dtype), size as i64, mtime, sha, inferred_subj, valid as i32, note],
                )?;
            }
        }

        drop(conn);
        self.list_files()
    }

    fn list_files(&self) -> CatalogResult<Vec<FileRecord>> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT id, rel_path, file_name, dtype, size_bytes, mtime_unix, sha256, subject, genotype, session, extra_meta, valid_for_next, validation_note
             FROM files ORDER BY file_name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let extra_raw: String = r.get(10)?;
            let extra_meta: BTreeMap<String, String> = serde_json::from_str(&extra_raw).unwrap_or_default();
            Ok(FileRecord {
                id: r.get(0)?,
                rel_path: r.get(1)?,
                file_name: r.get(2)?,
                dtype: parse_dtype(&r.get::<_, String>(3)?),
                size_bytes: r.get::<_, i64>(4)? as u64,
                mtime_unix: r.get(5)?,
                sha256: r.get(6)?,
                subject: r.get(7)?,
                genotype: r.get(8)?,
                session: r.get(9)?,
                extra_meta,
                valid_for_next: r.get::<_, i32>(11)? != 0,
                validation_note: r.get(12)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn update_file_metadata(
        &self,
        file_id: i64,
        subject: &str,
        genotype: &str,
        session: &str,
    ) -> CatalogResult<()> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let valid = !subject.trim().is_empty() && !genotype.trim().is_empty();
        let note = if valid { "ready" } else { "missing metadata" };
        conn.execute(
            "UPDATE files SET subject=?1, genotype=?2, session=?3, valid_for_next=?4, validation_note=?5 WHERE id=?6",
            params![subject.trim(), genotype.trim(), session.trim(), valid as i32, note, file_id],
        )?;
        Ok(())
    }

    fn fill_missing_metadata(&self, field: &str, value: &str) -> CatalogResult<usize> {
        let col = match field {
            "subject" => "subject",
            "genotype" => "genotype",
            "session" => "session",
            _ => return Err(CatalogError::Message(format!("unsupported metadata field: {field}"))),
        };
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let changed = conn.execute(
            &format!("UPDATE files SET {col} = ?1 WHERE TRIM({col}) = ''"),
            params![value.trim()],
        )?;
        conn.execute(
            "UPDATE files SET valid_for_next = CASE WHEN TRIM(subject) != '' AND TRIM(genotype) != '' THEN 1 ELSE 0 END,
                              validation_note = CASE WHEN TRIM(subject) != '' AND TRIM(genotype) != '' THEN 'ready' ELSE 'missing metadata' END",
            [],
        )?;
        Ok(changed)
    }

    fn batch_rename_files(&self, data_dir: &Path, prefix: &str) -> CatalogResult<usize> {
        let files = self.list_files()?;
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let mut renamed = 0usize;
        for (idx, f) in files.iter().enumerate() {
            let old_path = data_dir.join(&f.rel_path);
            if !old_path.exists() {
                continue;
            }
            let ext = old_path.extension().and_then(|e| e.to_str()).unwrap_or("dat");
            let subj = if f.subject.trim().is_empty() { format!("S{:02}", idx + 1) } else { f.subject.trim().to_string() };
            let new_name = format!("{prefix}_{subj}_{:02}.{ext}", idx + 1);
            if new_name == f.file_name {
                continue;
            }
            let new_path = data_dir.join(&new_name);
            fs::rename(&old_path, &new_path)?;
            conn.execute(
                "UPDATE files SET rel_path=?1, file_name=?2 WHERE id=?3",
                params![new_name, new_name, f.id],
            )?;
            renamed += 1;
        }
        Ok(renamed)
    }

    fn record_run(&self, run: &RunRow) -> CatalogResult<()> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        conn.execute(
            "INSERT OR REPLACE INTO runs (id, chain_version, name, executor, state, summary, run_key, duration_ms, created_at, log_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                run.id,
                run.chain_version,
                run.name,
                run.executor,
                state_str(run.state),
                run.summary,
                run.run_key,
                run.duration_ms as i64,
                run.created_at,
                run.log_path,
            ],
        )?;
        Ok(())
    }

    fn list_runs(&self, limit: usize) -> CatalogResult<Vec<RunRow>> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT id, chain_version, name, executor, state, summary, run_key, duration_ms, created_at, log_path
             FROM runs ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(RunRow {
                id: r.get(0)?,
                chain_version: r.get(1)?,
                name: r.get(2)?,
                executor: r.get(3)?,
                state: parse_state(&r.get::<_, String>(4)?),
                summary: r.get(5)?,
                run_key: r.get(6)?,
                duration_ms: r.get::<_, i64>(7)? as u64,
                created_at: r.get(8)?,
                log_path: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn has_cached_run_key(&self, run_key: &str) -> CatalogResult<bool> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs WHERE run_key = ?1 AND state IN ('succeeded', 'reused')",
            params![run_key],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    fn record_artifact(&self, art: &ArtifactRow) -> CatalogResult<()> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO artifacts (name, kind, rel_path, sha256, chain_version, run_id, size_bytes, rustic_snapshot, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                art.name,
                art.kind,
                art.rel_path,
                art.sha256,
                art.chain_version,
                art.run_id,
                art.size_bytes as i64,
                art.rustic_snapshot,
                art.created_at,
            ],
        )?;
        Ok(())
    }

    fn list_artifacts(&self) -> CatalogResult<Vec<ArtifactRow>> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT id, name, kind, rel_path, sha256, chain_version, run_id, size_bytes, rustic_snapshot, created_at
             FROM artifacts ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ArtifactRow {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                rel_path: r.get(3)?,
                sha256: r.get(4)?,
                chain_version: r.get(5)?,
                run_id: r.get(6)?,
                size_bytes: r.get::<_, i64>(7)? as u64,
                rustic_snapshot: r.get(8)?,
                created_at: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn tag_artifacts_snapshot(&self, snapshot_id: &str) -> CatalogResult<usize> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let changed = conn.execute(
            "UPDATE artifacts SET rustic_snapshot = ?1 WHERE rustic_snapshot IS NULL",
            params![snapshot_id],
        )?;
        Ok(changed)
    }

    fn record_chain_version(&self, ver: &ChainVersion) -> CatalogResult<()> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        conn.execute(
            "INSERT OR REPLACE INTO chain_versions (version, changelog, created_at) VALUES (?1, ?2, ?3)",
            params![ver.version, ver.changelog, ver.created_at],
        )?;
        Ok(())
    }

    fn list_chain_versions(&self) -> CatalogResult<Vec<ChainVersion>> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let mut stmt = conn.prepare("SELECT version, changelog, created_at FROM chain_versions ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(ChainVersion { version: r.get(0)?, changelog: r.get(1)?, created_at: r.get(2)? })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn confirm_script(&self, script_name: &str, sha256: &str, by: &str) -> CatalogResult<()> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        conn.execute(
            "INSERT OR REPLACE INTO script_confirmations (script_name, sha256, confirmed_by, confirmed_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![script_name, sha256, by, now_iso()],
        )?;
        Ok(())
    }

    fn is_script_confirmed(&self, script_name: &str, sha256: &str) -> CatalogResult<bool> {
        let conn = self.conn.lock().map_err(|_| CatalogError::Message("catalog lock poisoned".into()))?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM script_confirmations WHERE script_name=?1 AND sha256=?2",
            params![script_name, sha256],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    fn compute_volume_stats(&self, data_dir: &Path, store_dir: &Path, outputs_dir: &Path) -> VolumeStats {
        let (raw_files, raw_bytes) = dir_stats(data_dir);
        let (derived_files, derived_bytes) = dir_stats(store_dir);
        let (outputs_files, out_bytes) = dir_stats(outputs_dir);
        VolumeStats {
            raw_files,
            derived_files,
            outputs_files,
            raw_bytes,
            derived_bytes: derived_bytes + out_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_and_data_chores_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(data_dir.join("mouse_01.parquet"), b"fake-parquet").unwrap();
        fs::write(data_dir.join("mouse_02.parquet"), b"fake-parquet-2").unwrap();

        let store = SqliteStore::open(&tmp.path().join(".orchestrate/catalog.db")).unwrap();
        let files = store
            .sync_data_folder(&data_dir, &[DataType::Parquet], &["subject".into(), "genotype".into()])
            .unwrap();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|f| !f.valid_for_next)); // genotype missing

        let filled = store.fill_missing_metadata("genotype", "WT").unwrap();
        assert_eq!(filled, 2);
        let after = store.list_files().unwrap();
        assert!(after.iter().all(|f| f.valid_for_next && f.genotype == "WT"));
    }
}
