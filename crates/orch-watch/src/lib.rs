//! Folders orch watches for new data. Polling, on purpose: instruments write to network shares and
//! container volumes where file-system events do not arrive, and a scan every few seconds costs
//! nothing next to the data.
//!
//! A [`Watcher`] scans its folder for names matching its pattern (files, or folders such as
//! `*.zarr`, whose size is the total of their files). An entry is [`Found`] once its size and
//! latest modification time have not changed for the stability period: an instrument still
//! writing it is waited for. Each entry is found once per change; whether its bytes are already
//! known is the database's question (`orch-db` `find_external`), asked before anything is hashed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orch_store::size_and_mtime;

/// A stable entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub bytes: u64,
    pub mtime_unix: i64,
}

#[derive(Debug, Clone)]
struct Seen {
    bytes: u64,
    mtime_unix: i64,
    /// When it last changed (or was first seen).
    since: Instant,
    /// Already handed over in this state.
    reported: bool,
}

/// One watched folder.
#[derive(Debug, Clone)]
pub struct Watcher {
    folder: PathBuf,
    pattern: String,
    stable: Duration,
    recursive: bool,
    seen: BTreeMap<PathBuf, Seen>,
}

impl Watcher {
    pub fn new(folder: impl Into<PathBuf>, pattern: &str, stable: Duration, recursive: bool) -> Self {
        Self { folder: folder.into(), pattern: pattern.to_string(), stable, recursive, seen: BTreeMap::new() }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Looks at the folder now; returns the entries that became stable since the last scan. A
    /// folder that cannot be read (a share that went away) is an error; the next scan tries again.
    pub fn scan(&mut self, now: Instant) -> std::io::Result<Vec<Found>> {
        let mut present = Vec::new();
        collect(&self.folder, &self.pattern, self.recursive, &mut present)?;
        let mut found = Vec::new();
        for path in &present {
            // Gone or unreadable between listing and looking: the next scan sees it again
            let Ok((bytes, mtime_unix)) = size_and_mtime(path) else { continue };
            let seen = self.seen.entry(path.clone()).or_insert(Seen { bytes, mtime_unix, since: now, reported: false });
            if seen.bytes != bytes || seen.mtime_unix != mtime_unix {
                *seen = Seen { bytes, mtime_unix, since: now, reported: false };
            }
            if !seen.reported && now.duration_since(seen.since) >= self.stable {
                seen.reported = true;
                found.push(Found { path: path.clone(), bytes, mtime_unix });
            }
        }
        self.seen.retain(|path, _| present.contains(path));
        Ok(found)
    }
}

fn collect(folder: &Path, pattern: &str, recursive: bool, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        // Hidden and partial files (".x.tmp", "x.part") are what copies look like midway
        if name.starts_with('.') || name.ends_with(".part") || name.ends_with(".tmp") {
            continue;
        }
        if matches(pattern, name) {
            out.push(path);
        } else if recursive && entry.file_type()?.is_dir() {
            collect(&path, pattern, recursive, out)?;
        }
    }
    Ok(())
}

/// Whether `name` matches `pattern`: `*` any characters (none too), `?` one character.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni) = (0, 0);
    // The last `*` seen and the name position it was tried at, to backtrack to
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(matches("*", "anything.bin"));
        assert!(matches("*.ap.bin", "mouse1_g0_t0.imec0.ap.bin"));
        assert!(!matches("*.ap.bin", "mouse1_g0_t0.imec0.lf.bin"));
        assert!(matches("run_??.zarr", "run_07.zarr"));
        assert!(!matches("run_??.zarr", "run_7.zarr"));
        assert!(matches("*a*b*", "xxaybzz"));
        assert!(!matches("a*", "ba"));
    }

    #[test]
    fn hands_over_an_entry_once_it_stops_changing() {
        let dir = std::env::temp_dir().join(format!("orch-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let file = dir.join("a.bin");
        std::fs::write(&file, b"half").unwrap();
        std::fs::write(dir.join("sub/b.bin"), b"deep").unwrap();
        std::fs::write(dir.join("a.bin.part"), b"copying").unwrap();

        let mut watcher = Watcher::new(&dir, "*.bin", Duration::from_secs(10), false);
        let t0 = Instant::now();
        assert!(watcher.scan(t0).unwrap().is_empty(), "nothing is stable yet");
        std::fs::write(&file, b"half, then whole").unwrap();
        assert!(watcher.scan(t0 + Duration::from_secs(11)).unwrap().is_empty(), "it changed: the wait restarts");
        let found = watcher.scan(t0 + Duration::from_secs(22)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].path.as_path(), found[0].bytes), (file.as_path(), 16));
        assert!(watcher.scan(t0 + Duration::from_secs(40)).unwrap().is_empty(), "found once");

        let mut deep = Watcher::new(&dir, "*.bin", Duration::ZERO, true);
        assert_eq!(deep.scan(t0).unwrap().len(), 2);
    }
}
