//! Headless-testable MVVM view-models for `kitchen-orchestrate` (zero GPUI dependency).
//!
//! Owns the Projects (Volumes) list, Containers & Images manager state, active Project studio
//! (merged Review + Runs + versioned Chain + Data Explorer + Artifacts), and dispatches all work
//! through [`OrchestrateRuntime`].

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use orchestrate_catalog::{ArtifactRow, CatalogStore, RunRow};
use orchestrate_executors::EngineStatus;
pub use orchestrate_model::{
    ChainEdge, ChainNode, ChainNodeKind, ChainSpec, ChainVersion, ContainerInfo, ContainerState,
    DataOpStep, DataType, ExecutorKind, FileRecord, ImageInfo, InstalledApp, LocalConfig,
    PipelineRef, ProjectManifest, ProjectPaths, RunState, TriggerKind, TriggerSpec, VolumeStats,
};
use orchestrate_runtime::{OpenProject, OrchestrateRuntime};
use orchestrate_scheduler::ChainRunReport;

/// Summary card for one project shown on the Projects (Volumes) landing page.
#[derive(Debug, Clone)]
pub struct ProjectCard {
    pub path: PathBuf,
    pub name: String,
    pub description: String,
    pub active_version: String,
    pub state: RunState,
    pub state_label: String,
    pub volume: VolumeStats,
    pub warnings: Vec<String>,
    pub schedule_summary: String,
}

/// Root ViewModel for a `kitchen-orchestrate` window.
pub struct OrchestrateViewModel {
    pub runtime: OrchestrateRuntime,
    pub executor: ExecutorKind,
    pub engine: EngineStatus,
    pub projects: Vec<ProjectCard>,
    pub containers: Vec<ContainerInfo>,
    pub images: Vec<ImageInfo>,

    /// Currently opened project (when inside a project's Workflow / Data Explorer / Artifacts).
    pub active_project: Option<OpenProject>,
    pub active_files: Vec<FileRecord>,
    pub active_runs: Vec<RunRow>,
    pub active_artifacts: Vec<ArtifactRow>,
    pub active_versions: Vec<ChainVersion>,
    pub active_volume: VolumeStats,

    pub selected_node_id: String,
    pub selected_file_id: Option<i64>,
    pub selected_run_id: Option<String>,
    pub last_log: String,
    pub status: String,
    pub error: Option<String>,
}

impl OrchestrateViewModel {
    pub fn new(runtime: OrchestrateRuntime) -> Self {
        let executor = runtime.config.default_executor;
        let engine = runtime.probe_engine(executor);
        let containers = runtime.list_containers(executor);
        let images = runtime.list_images(executor);

        let mut vm = Self {
            runtime,
            executor,
            engine,
            projects: Vec::new(),
            containers,
            images,
            active_project: None,
            active_files: Vec::new(),
            active_runs: Vec::new(),
            active_artifacts: Vec::new(),
            active_versions: Vec::new(),
            active_volume: VolumeStats::default(),
            selected_node_id: "data".into(),
            selected_file_id: None,
            selected_run_id: None,
            last_log: String::new(),
            status: "Ready".into(),
            error: None,
        };
        vm.refresh_projects();
        vm
    }

    pub fn set_executor(&mut self, kind: ExecutorKind) {
        self.executor = kind;
        self.runtime.config.default_executor = kind;
        self.runtime.save_config();
        self.refresh_engine();
        self.status = format!("Execution target set to {}", kind.label());
    }

    pub fn refresh_engine(&mut self) {
        self.engine = self.runtime.probe_engine(self.executor);
        self.containers = self.runtime.list_containers(self.executor);
        self.images = self.runtime.list_images(self.executor);
    }

    pub fn refresh_projects(&mut self) {
        let known = self.runtime.config.known_projects.clone();
        let mut cards = Vec::new();
        for dir in known {
            if !dir.exists() {
                continue;
            }
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Project".into());
            if let Ok(proj) = self.runtime.open_or_create_project(&dir, &name) {
                let files = proj.catalog.list_files().unwrap_or_default();
                let invalid = files.iter().filter(|f| !f.valid_for_next).count();
                let vol = self.runtime.project_volume_stats(&proj);
                let mut warnings = Vec::new();
                if invalid > 0 {
                    warnings.push(format!("{invalid} of {} file(s) in data/ need metadata or datatype check.", files.len()));
                }
                if files.is_empty() {
                    warnings.push("data/ folder is empty — drop files in or import via Data Explorer.".into());
                }
                let (state, state_label) = if invalid > 0 {
                    (RunState::Warning, format!("{invalid} warning"))
                } else {
                    (RunState::Succeeded, "Healthy".into())
                };
                let active_trigs: Vec<String> = proj
                    .manifest
                    .triggers
                    .iter()
                    .filter(|t| t.enabled)
                    .map(|t| t.label.clone())
                    .collect();
                let schedule_summary = if active_trigs.is_empty() {
                    "Manual".into()
                } else {
                    format!("{} trigger(s) active", active_trigs.len())
                };
                cards.push(ProjectCard {
                    path: dir,
                    name: proj.manifest.name,
                    description: proj.manifest.description,
                    active_version: proj.manifest.active_chain_version,
                    state,
                    state_label,
                    volume: vol,
                    warnings,
                    schedule_summary,
                });
            }
        }
        self.projects = cards;
    }

    /// Creates or opens a project folder and loads its catalog, runs, versions, and artifacts.
    pub fn open_project(&mut self, dir: &Path, name: &str) {
        match self.runtime.open_or_create_project(dir, name) {
            Ok(proj) => {
                self.status = format!("Opened project {}", proj.manifest.name);
                self.error = None;
                self.active_project = Some(proj);
                self.refresh_active_project();
                self.refresh_projects();
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.status = "Could not open project".into();
            }
        }
    }

    pub fn close_project(&mut self) {
        self.active_project = None;
        self.active_files.clear();
        self.active_runs.clear();
        self.active_artifacts.clear();
        self.refresh_projects();
    }

    pub fn refresh_active_project(&mut self) {
        let Some(proj) = &self.active_project else { return };
        let expected = proj
            .chain
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                ChainNodeKind::DataFolder { expected_dtypes, .. } => Some(expected_dtypes.clone()),
                _ => None,
            })
            .unwrap_or_default();
        self.active_files = proj
            .catalog
            .sync_data_folder(&proj.paths.data_dir, &expected, &proj.manifest.required_metadata)
            .unwrap_or_default();
        if self.selected_file_id.is_none() {
            self.selected_file_id = self.active_files.first().map(|f| f.id);
        }
        self.active_runs = proj.catalog.list_runs(30).unwrap_or_default();
        if self.selected_run_id.is_none() {
            self.selected_run_id = self.active_runs.first().map(|r| r.id.clone());
        }
        self.active_artifacts = proj.catalog.list_artifacts().unwrap_or_default();
        self.active_versions = proj.catalog.list_chain_versions().unwrap_or_default();
        self.active_volume = self.runtime.project_volume_stats(proj);
    }

    /// Runs the active project's chain (optionally reusing cached `run_key` stages).
    pub fn run_active_chain(&mut self, allow_cache: bool) -> Option<ChainRunReport> {
        let proj = self.active_project.as_mut()?;
        let report = self.runtime.run_chain(proj, self.executor, allow_cache);
        for (nid, st) in &report.node_states {
            if let Some(node) = proj.chain.nodes.iter_mut().find(|n| &n.id == nid) {
                node.state = *st;
            }
        }
        self.last_log = report.log_text.clone();
        self.selected_run_id = Some(report.run_id.clone());
        self.status = format!(
            "Chain {} {} ({} ms)",
            proj.chain.version,
            report.state.label(),
            report.duration_ms
        );
        self.refresh_active_project();
        self.refresh_projects();
        Some(report)
    }

    /// Saves a new immutable chain version (e.g. `v1.0` → `v1.1`).
    pub fn bump_chain_version(&mut self, changelog: &str) {
        let Some(proj) = self.active_project.as_mut() else { return };
        let minor = proj
            .chain
            .version
            .split('.')
            .nth(1)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0)
            + 1;
        let next_ver = format!("v1.{minor}");
        proj.chain.version = next_ver.clone();
        proj.chain.changelog = changelog.to_string();
        proj.manifest.active_chain_version = next_ver.clone();
        let _ = proj.manifest.save(&proj.paths.manifest);
        let chain_file = proj.paths.chains_dir.join(format!("{next_ver}.chain.json"));
        let _ = std::fs::write(&chain_file, serde_json::to_string_pretty(&proj.chain).unwrap_or_default());
        let _ = proj.catalog.record_chain_version(&ChainVersion {
            version: next_ver.clone(),
            changelog: changelog.to_string(),
            created_at: Timestamp::now().to_string(),
        });
        self.status = format!("Saved Chain {next_ver}");
        self.refresh_active_project();
    }

    /// Data Chore: fills missing metadata (`genotype` / `subject`) in the active project's catalog.
    pub fn fill_missing_metadata(&mut self, field: &str, value: &str) {
        let Some(proj) = &self.active_project else { return };
        match proj.catalog.fill_missing_metadata(field, value) {
            Ok(n) => {
                self.status = format!("Filled missing `{field}` on {n} file(s)");
                self.refresh_active_project();
                self.refresh_projects();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Data Chore: batch-renames files in `data/` using `{prefix}_{subject}_{index}.{ext}`.
    pub fn batch_rename_files(&mut self, prefix: &str) {
        let Some(proj) = &self.active_project else { return };
        match proj.catalog.batch_rename_files(&proj.paths.data_dir, prefix) {
            Ok(n) => {
                self.status = format!("Renamed {n} file(s) in data/");
                self.refresh_active_project();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Launches a locally installed neuro-kitchen app (`Open with`) for the given file.
    pub fn open_file_with(&mut self, app_id: &str, rel_path: &str) {
        let Some(proj) = &self.active_project else { return };
        let full = proj.paths.data_dir.join(rel_path);
        match self.runtime.open_file_with_app(app_id, &full) {
            Ok(()) => self.status = format!("Opened {rel_path} in {app_id}"),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Toggles a trigger (folder watch or cron schedule) and persists `project.toml`.
    pub fn toggle_trigger(&mut self, trigger_id: &str) {
        let Some(proj) = self.active_project.as_mut() else { return };
        let msg = if let Some(t) = proj.manifest.triggers.iter_mut().find(|t| t.id == trigger_id) {
            t.enabled = !t.enabled;
            Some(format!("{} {}", t.label, if t.enabled { "enabled" } else { "disabled" }))
        } else {
            None
        };
        if let Some(m) = msg {
            let _ = proj.manifest.save(&proj.paths.manifest);
            self.status = m;
        }
    }

    /// Dispatch command preview for the currently selected node in Workflow.
    pub fn selected_node_dispatch_preview(&self) -> String {
        let Some(proj) = &self.active_project else { return String::new() };
        let Some(node) = proj.chain.nodes.iter().find(|n| n.id == self.selected_node_id) else {
            return String::new();
        };
        match &node.kind {
            ChainNodeKind::AppStage { app, image, requires_gpu, ram_gb, .. } => {
                orchestrate_executors::preview_dispatch(
                    self.executor,
                    app,
                    image,
                    &proj.paths.store_dir,
                    *requires_gpu,
                    *ram_gb,
                )
            }
            ChainNodeKind::RusticBackup { repository, tags } => {
                let repo = proj.paths.root.join(repository);
                format!("rustic -r {} backup {} --tag {}", repo.display(), proj.paths.outputs_dir.display(), tags.join(" --tag "))
            }
            ChainNodeKind::DataOps { steps, .. } => {
                format!("Polars Data Ops ({} step(s)) → outputs/{}/", steps.len(), proj.chain.version)
            }
            ChainNodeKind::DataFolder { rel_dir, .. } => {
                format!("SQLite catalog indexing {}/ ({} file(s))", rel_dir, self.active_files.len())
            }
        }
    }

    pub fn missing_metadata_count(&self) -> usize {
        self.active_files.iter().filter(|f| !f.valid_for_next).count()
    }
}
