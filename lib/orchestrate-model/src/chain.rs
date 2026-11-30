//! Versioned cross-app chains, inner pipeline references, Data Ops steps, triggers, and `RunState`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::DataType;

/// RunState visual grammar from `knowledge/app-design/components/RunState/README.md`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    #[default]
    Queued,
    Running,
    Succeeded,
    Reused,
    Failed,
    Warning,
}

impl RunState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Reused => "reused",
            Self::Failed => "failed",
            Self::Warning => "warning",
        }
    }
}

/// Reference to a versioned single-app pipeline stored in `.orchestrate/pipelines/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineRef {
    pub app: String,
    pub name: String,
    pub version: String,
}

/// Polars Data Ops step runnable directly inside a Chain's DataOps node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DataOpStep {
    MergeParquet { glob: String },
    JoinMetadata { on: String, columns: Vec<String> },
    DropNulls { columns: Vec<String> },
    FillNullMedian { columns: Vec<String> },
    Filter { column: String, cmp: String, value: String },
    ExportJson { filename: String, include_lineage: bool },
}

/// Kind of node inside a cross-app Chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChainNodeKind {
    DataFolder {
        rel_dir: String,
        expected_dtypes: Vec<DataType>,
    },
    AppStage {
        app: String,
        image: String,
        pipeline: PipelineRef,
        requires_gpu: bool,
        ram_gb: u32,
    },
    DataOps {
        version: String,
        steps: Vec<DataOpStep>,
    },
    RusticBackup {
        repository: String,
        tags: Vec<String>,
    },
}

/// One positioned node in a versioned cross-app Chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChainNode {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: ChainNodeKind,
    pub output_port: String,
    #[serde(default)]
    pub state: RunState,
}

/// Directed edge between two nodes in a Chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainEdge {
    pub from_node: String,
    pub to_node: String,
    pub port_label: String,
}

/// Complete cross-app Chain definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChainSpec {
    pub name: String,
    pub version: String,
    pub changelog: String,
    pub nodes: Vec<ChainNode>,
    pub edges: Vec<ChainEdge>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// Lightweight version record for the chain version switcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainVersion {
    pub version: String,
    pub changelog: String,
    pub created_at: String,
}

/// Trigger type that automatically starts a project's chain or backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TriggerKind {
    WatchFolder { debounce_ms: u64 },
    Cron { expr: String },
    Manual,
}

/// Enabled/disabled schedule or watcher attached to a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSpec {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub kind: TriggerKind,
}

impl TriggerSpec {
    pub fn watch_folder(debounce_ms: u64) -> Self {
        Self {
            id: "watch-data".into(),
            label: "Watch data/ folder (on new file added)".into(),
            enabled: true,
            kind: TriggerKind::WatchFolder { debounce_ms },
        }
    }

    pub fn cron(expr: impl Into<String>, label: impl Into<String>, enabled: bool) -> Self {
        let expr = expr.into();
        Self {
            id: format!("cron-{}", expr.replace(' ', "_")),
            label: label.into(),
            enabled,
            kind: TriggerKind::Cron { expr },
        }
    }
}

impl ChainSpec {
    /// Default starter cross-app chain: `data/` → `lucem` → `Data Ops (Polars)` → `garnish` + `rustic`.
    pub fn default_histology_chain() -> Self {
        Self {
            name: "Cohort Analysis Chain".into(),
            version: "v1.0".into(),
            changelog: "Initial data folder → lucem → Polars merge → garnish plots & JSON + rustic backup".into(),
            nodes: vec![
                ChainNode {
                    id: "data".into(),
                    title: "data/".into(),
                    subtitle: "Project data folder".into(),
                    kind: ChainNodeKind::DataFolder {
                        rel_dir: "data".into(),
                        expected_dtypes: vec![DataType::OmeTiff, DataType::Parquet, DataType::Csv, DataType::SpikeGlx],
                    },
                    output_port: "files".into(),
                    state: RunState::Queued,
                },
                ChainNode {
                    id: "lucem".into(),
                    title: "lucem".into(),
                    subtitle: "tile_cell_detect (GPU)".into(),
                    kind: ChainNodeKind::AppStage {
                        app: "lucem".into(),
                        image: "ghcr.io/neuro-kitchen/lucem-headless:0.4".into(),
                        pipeline: PipelineRef {
                            app: "lucem".into(),
                            name: "tile_cell_detect".into(),
                            version: "v1.0".into(),
                        },
                        requires_gpu: true,
                        ram_gb: 16,
                    },
                    output_port: "N × parquet".into(),
                    state: RunState::Queued,
                },
                ChainNode {
                    id: "dataops".into(),
                    title: "Data Ops (Polars)".into(),
                    subtitle: "merge_parquet · join_metadata · drop_nulls".into(),
                    kind: ChainNodeKind::DataOps {
                        version: "v1.0".into(),
                        steps: vec![
                            DataOpStep::MergeParquet { glob: "*.parquet".into() },
                            DataOpStep::JoinMetadata {
                                on: "file_name".into(),
                                columns: vec!["subject".into(), "genotype".into()],
                            },
                            DataOpStep::DropNulls { columns: vec![] },
                            DataOpStep::ExportJson {
                                filename: "cohort_summary.json".into(),
                                include_lineage: true,
                            },
                        ],
                    },
                    output_port: "cohort.parquet".into(),
                    state: RunState::Queued,
                },
                ChainNode {
                    id: "garnish".into(),
                    title: "garnish".into(),
                    subtitle: "welch_anova · plots + json".into(),
                    kind: ChainNodeKind::AppStage {
                        app: "garnish".into(),
                        image: "ghcr.io/neuro-kitchen/garnish-cli:0.1".into(),
                        pipeline: PipelineRef {
                            app: "garnish".into(),
                            name: "cohort_welch_report".into(),
                            version: "v1.0".into(),
                        },
                        requires_gpu: false,
                        ram_gb: 4,
                    },
                    output_port: "svg + json".into(),
                    state: RunState::Queued,
                },
                ChainNode {
                    id: "backup".into(),
                    title: "rustic backup".into(),
                    subtitle: "Incremental encrypted snapshot".into(),
                    kind: ChainNodeKind::RusticBackup {
                        repository: ".orchestrate/backup-repo".into(),
                        tags: vec!["orchestrate".into()],
                    },
                    output_port: "snapshot".into(),
                    state: RunState::Queued,
                },
            ],
            edges: vec![
                ChainEdge { from_node: "data".into(), to_node: "lucem".into(), port_label: "OME-TIFF".into() },
                ChainEdge { from_node: "lucem".into(), to_node: "dataops".into(), port_label: "N × parquet".into() },
                ChainEdge { from_node: "dataops".into(), to_node: "garnish".into(), port_label: "cohort.parquet".into() },
                ChainEdge { from_node: "dataops".into(), to_node: "backup".into(), port_label: "store snapshot".into() },
            ],
            metadata: BTreeMap::new(),
        }
    }
}
