//! Project folder scaffolding (`New Project → select folder`), manifest (`project.toml`),
//! detected scientific datatypes, and catalog file records.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{ExecutorKind, ModelResult, TriggerSpec};

/// Scientific file datatypes recognized in a project's `data/` folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataType {
    SpikeGlx,
    Nwb,
    OmeTiff,
    Zarr,
    Parquet,
    Csv,
    Json,
    Unknown,
}

impl DataType {
    pub fn label(self) -> &'static str {
        match self {
            Self::SpikeGlx => "SpikeGLX",
            Self::Nwb => "NWB",
            Self::OmeTiff => "OME-TIFF",
            Self::Zarr => "Zarr",
            Self::Parquet => "Parquet",
            Self::Csv => "CSV",
            Self::Json => "JSON",
            Self::Unknown => "Unknown",
        }
    }

    /// Detects datatype from file name / extension.
    pub fn from_path(path: &Path) -> Self {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        if name.ends_with(".ap.bin") || name.ends_with(".lf.bin") || name.ends_with(".nidq.bin") {
            return Self::SpikeGlx;
        }
        if name.ends_with(".ome.tif") || name.ends_with(".ome.tiff") || name.ends_with(".tif") || name.ends_with(".tiff") {
            return Self::OmeTiff;
        }
        match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("nwb") => Self::Nwb,
            Some("zarr") => Self::Zarr,
            Some("parquet") => Self::Parquet,
            Some("csv" | "tsv") => Self::Csv,
            Some("json" | "ndjson") => Self::Json,
            _ => Self::Unknown,
        }
    }

    /// Default neuro-kitchen app that opens this datatype.
    pub fn default_app(self) -> &'static str {
        match self {
            Self::SpikeGlx | Self::Nwb => "dsp-kitchen",
            Self::OmeTiff | Self::Zarr => "lucem",
            Self::Parquet | Self::Csv | Self::Json => "garnish",
            Self::Unknown => "garnish",
        }
    }
}

/// One native file indexed in `.orchestrate/catalog.db`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRecord {
    pub id: i64,
    pub rel_path: String,
    pub file_name: String,
    pub dtype: DataType,
    pub size_bytes: u64,
    pub mtime_unix: i64,
    pub sha256: String,
    pub subject: String,
    pub genotype: String,
    pub session: String,
    #[serde(default)]
    pub extra_meta: BTreeMap<String, String>,
    pub valid_for_next: bool,
    pub validation_note: String,
}

/// Human-readable project manifest saved at `<project>/project.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub active_chain_version: String,
    #[serde(default)]
    pub default_executor: ExecutorKind,
    #[serde(default)]
    pub triggers: Vec<TriggerSpec>,
    #[serde(default)]
    pub rustic_repo: Option<String>,
    #[serde(default)]
    pub required_metadata: Vec<String>,
}

impl ProjectManifest {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: "Neuro-kitchen orchestrated project".into(),
            active_chain_version: "v1.0".into(),
            default_executor: ExecutorKind::DockerOci,
            triggers: vec![
                TriggerSpec::watch_folder(1500),
                TriggerSpec::cron("0 2 * * 1", "Weekly cohort re-run (Mon 02:00)", false),
            ],
            rustic_repo: None,
            required_metadata: vec!["subject".into(), "genotype".into()],
        }
    }

    pub fn load(path: &Path) -> ModelResult<Self> {
        let text = std::fs::read_to_string(path)?;
        Ok(toml::from_str(&text)?)
    }

    pub fn save(&self, path: &Path) -> ModelResult<()> {
        let text = toml::to_string_pretty(self)?;
        std::fs::write(path, text)?;
        Ok(())
    }
}

/// Canonical paths inside a `kitchen-orchestrate` project folder.
#[derive(Debug, Clone)]
pub struct ProjectPaths {
    pub root: PathBuf,
    pub manifest: PathBuf,
    pub data_dir: PathBuf,
    pub outputs_dir: PathBuf,
    pub scripts_dir: PathBuf,
    pub state_dir: PathBuf,
    pub catalog_db: PathBuf,
    pub store_dir: PathBuf,
    pub chains_dir: PathBuf,
    pub pipelines_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl ProjectPaths {
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let state_dir = root.join(".orchestrate");
        Self {
            manifest: root.join("project.toml"),
            data_dir: root.join("data"),
            outputs_dir: root.join("outputs"),
            scripts_dir: root.join("scripts"),
            catalog_db: state_dir.join("catalog.db"),
            store_dir: state_dir.join("store"),
            chains_dir: state_dir.join("chains"),
            pipelines_dir: state_dir.join("pipelines"),
            logs_dir: state_dir.join("logs"),
            state_dir,
            root,
        }
    }
}

/// Scaffolds a clean project folder on disk (`New Project → select folder`).
pub fn scaffold_project(root: &Path, name: &str) -> ModelResult<(ProjectPaths, ProjectManifest)> {
    let paths = ProjectPaths::from_root(root);
    for dir in [
        &paths.root,
        &paths.data_dir,
        &paths.outputs_dir,
        &paths.scripts_dir,
        &paths.state_dir,
        &paths.store_dir,
        &paths.chains_dir,
        &paths.pipelines_dir,
        &paths.logs_dir,
    ] {
        std::fs::create_dir_all(dir)?;
    }

    let manifest = if paths.manifest.exists() {
        ProjectManifest::load(&paths.manifest)?
    } else {
        let m = ProjectManifest::new(name);
        m.save(&paths.manifest)?;
        m
    };

    Ok((paths, manifest))
}
