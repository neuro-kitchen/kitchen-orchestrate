//! Kiri-inspired container, image, volume, and executor descriptors for neuro-kitchen apps.

use serde::{Deserialize, Serialize};

/// Pluggable execution target for chains and containers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutorKind {
    LocalNative,
    #[default]
    DockerOci,
    KiriOci,
    SlurmApptainer,
    AwsBatch,
}

impl ExecutorKind {
    pub const ALL: [Self; 5] = [
        Self::KiriOci,
        Self::DockerOci,
        Self::LocalNative,
        Self::SlurmApptainer,
        Self::AwsBatch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::KiriOci => "Kiri (OCI)",
            Self::DockerOci => "Docker (OCI)",
            Self::LocalNative => "Local native",
            Self::SlurmApptainer => "Slurm + Apptainer (HPC)",
            Self::AwsBatch => "AWS Batch",
        }
    }
}

/// Live state of a managed neuro-kitchen container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerState {
    Running,
    Warm,
    Stopped,
    Failed,
}

impl ContainerState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Warm => "Warm",
            Self::Stopped => "Stopped",
            Self::Failed => "Failed",
        }
    }
}

/// One container managed by `kitchen-orchestrate` (grouped by project stack in the UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub app: String,
    pub image: String,
    pub project_name: String,
    pub state: ContainerState,
    pub uptime: String,
    pub size_mb: u64,
    pub gpu_attached: bool,
    pub mounted_volume: String,
}

/// One small per-app neuro-kitchen OCI image managed in the Images view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub app: String,
    pub repository: String,
    pub tag: String,
    pub size_mb: u64,
    pub pulled: bool,
    pub protocol_version: u32,
    pub ops: Vec<String>,
}

/// Per-project volume storage stats (raw vs. derived files, matching the Kiri Volumes concept).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeStats {
    pub raw_files: usize,
    pub derived_files: usize,
    pub outputs_files: usize,
    pub raw_bytes: u64,
    pub derived_bytes: u64,
}

impl VolumeStats {
    pub fn human_bytes(bytes: u64) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = KB * 1024.0;
        const GB: f64 = MB * 1024.0;
        let b = bytes as f64;
        if b >= GB {
            format!("{:.1} GB", b / GB)
        } else if b >= MB {
            format!("{:.1} MB", b / MB)
        } else if b >= KB {
            format!("{:.1} KB", b / KB)
        } else {
            format!("{bytes} B")
        }
    }
}

/// Built-in catalog of small per-app neuro-kitchen OCI images.
pub fn kitchen_app_images() -> Vec<ImageInfo> {
    vec![
        ImageInfo {
            app: "neuro-convert".into(),
            repository: "ghcr.io/neuro-kitchen/neuro-convert".into(),
            tag: "0.1".into(),
            size_mb: 42,
            pulled: true,
            protocol_version: 2,
            ops: vec!["spikeglx_to_nwb".into(), "openephys_to_nwb".into(), "czi_to_ome_zarr".into()],
        },
        ImageInfo {
            app: "dsp-kitchen".into(),
            repository: "ghcr.io/neuro-kitchen/dspk-headless".into(),
            tag: "0.12".into(),
            size_mb: 185,
            pulled: true,
            protocol_version: 2,
            ops: vec!["bandpass_car".into(), "kilosort4_sort".into(), "quality_metrics".into()],
        },
        ImageInfo {
            app: "lucem".into(),
            repository: "ghcr.io/neuro-kitchen/lucem-headless".into(),
            tag: "0.4".into(),
            size_mb: 160,
            pulled: false,
            protocol_version: 2,
            ops: vec!["tile_cell_detect".into(), "stitch_pyramid".into(), "region_counts".into()],
        },
        ImageInfo {
            app: "garnish".into(),
            repository: "ghcr.io/neuro-kitchen/garnish-cli".into(),
            tag: "0.1".into(),
            size_mb: 38,
            pulled: true,
            protocol_version: 2,
            ops: vec!["polars_curate".into(), "welch_anova".into(), "pca_kmeans".into(), "figure_export".into()],
        },
    ]
}
