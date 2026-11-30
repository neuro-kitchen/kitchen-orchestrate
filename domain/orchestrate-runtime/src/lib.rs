//! Top-level headless orchestrator runtime assembling the SQLite catalog, Polars Data Ops,
//! `rustic` backups, Kiri/Docker/Local/Slurm executors, chain versioning, and local app detection.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use jiff::Timestamp;
use orchestrate_catalog::{CatalogStore, SqliteStore};
use orchestrate_executors::EngineStatus;
use orchestrate_model::{
    ChainNodeKind, ChainSpec, ChainVersion, ContainerInfo, DataType, ExecutorKind, ImageInfo,
    LocalConfig, ProjectManifest, ProjectPaths, VolumeStats, scaffold_project,
};
use orchestrate_scheduler::ChainRunReport;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("model error: {0}")]
    Model(#[from] orchestrate_model::ModelError),
    #[error("catalog error: {0}")]
    Catalog(#[from] orchestrate_catalog::CatalogError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Message(String),
}

pub type RuntimeResult<T> = Result<T, RuntimeError>;

/// An opened project handle owning its paths, manifest, catalog, and active chain.
pub struct OpenProject {
    pub paths: ProjectPaths,
    pub manifest: ProjectManifest,
    pub catalog: Arc<SqliteStore>,
    pub chain: ChainSpec,
}

/// Machine-wide orchestrator runtime.
pub struct OrchestrateRuntime {
    pub config_path: PathBuf,
    pub config: LocalConfig,
}

impl OrchestrateRuntime {
    pub fn open_default() -> Self {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        let config_path = base.join("kitchen-orchestrate").join("orchestrate.toml");
        let mut config = LocalConfig::load_or_default(&config_path);
        detect_installed_apps(&mut config);
        let _ = config.save(&config_path);
        Self { config_path, config }
    }

    pub fn save_config(&self) {
        let _ = self.config.save(&self.config_path);
    }

    /// Creates or opens a project folder, scaffolds its tree, opens `.orchestrate/catalog.db`,
    /// and ensures a default versioned chain exists.
    pub fn open_or_create_project(&mut self, dir: &Path, name: &str) -> RuntimeResult<OpenProject> {
        let (paths, manifest) = scaffold_project(dir, name)?;
        let catalog = Arc::new(SqliteStore::open(&paths.catalog_db)?);

        let chain_file = paths.chains_dir.join(format!("{}.chain.json", manifest.active_chain_version));
        let chain = if chain_file.exists() {
            let raw = fs::read_to_string(&chain_file)?;
            serde_json::from_str(&raw).unwrap_or_else(|_| ChainSpec::default_histology_chain())
        } else {
            let def = ChainSpec::default_histology_chain();
            let _ = fs::write(&chain_file, serde_json::to_string_pretty(&def).unwrap_or_default());
            let _ = catalog.record_chain_version(&ChainVersion {
                version: def.version.clone(),
                changelog: def.changelog.clone(),
                created_at: Timestamp::now().to_string(),
            });
            def
        };

        let expected = expected_dtypes(&chain);
        let _ = catalog.sync_data_folder(&paths.data_dir, &expected, &manifest.required_metadata);

        self.config.register_project(paths.root.clone());
        self.save_config();

        Ok(OpenProject { paths, manifest, catalog, chain })
    }

    /// Runs the project's active chain using the selected executor.
    pub fn run_chain(
        &self,
        project: &OpenProject,
        executor: ExecutorKind,
        allow_cache: bool,
    ) -> ChainRunReport {
        orchestrate_scheduler::execute_chain(
            &project.paths,
            project.catalog.as_ref(),
            &project.chain,
            executor,
            allow_cache,
        )
    }

    /// Launches a locally installed neuro-kitchen app with the chosen file (`Open with`).
    pub fn open_file_with_app(&self, app_id: &str, file_path: &Path) -> RuntimeResult<()> {
        let Some(app) = self.config.apps.iter().find(|a| a.id == app_id && a.installed) else {
            return Err(RuntimeError::Message(format!("{app_id} is not installed locally")));
        };
        let bin = app
            .resolved_path
            .as_ref()
            .map(|p| p.as_os_str().to_os_string())
            .unwrap_or_else(|| app.binary.clone().into());
        Command::new(bin).arg(file_path).spawn()?;
        Ok(())
    }

    pub fn probe_engine(&self, kind: ExecutorKind) -> EngineStatus {
        orchestrate_executors::probe_engine(kind)
    }

    pub fn list_containers(&self, kind: ExecutorKind) -> Vec<ContainerInfo> {
        orchestrate_executors::list_containers(kind)
    }

    pub fn list_images(&self, kind: ExecutorKind) -> Vec<ImageInfo> {
        orchestrate_executors::list_images(kind)
    }

    pub fn project_volume_stats(&self, project: &OpenProject) -> VolumeStats {
        project.catalog.compute_volume_stats(
            &project.paths.data_dir,
            &project.paths.store_dir,
            &project.paths.outputs_dir,
        )
    }
}

fn expected_dtypes(chain: &ChainSpec) -> Vec<DataType> {
    chain
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            ChainNodeKind::DataFolder { expected_dtypes, .. } => Some(expected_dtypes.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Probes `PATH` for locally installed neuro-kitchen binaries so `Open with` adapts automatically.
pub fn detect_installed_apps(config: &mut LocalConfig) {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();
    for app in &mut config.apps {
        let found = dirs.iter().map(|d| d.join(&app.binary)).find(|p| p.is_file());
        app.installed = found.is_some();
        app.resolved_path = found;
    }
}
