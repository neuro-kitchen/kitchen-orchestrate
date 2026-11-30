//! Core domain types for `kitchen-orchestrate`: projects & volume layout, versioned cross-app
//! chains, triggers, container/image descriptors, run states, and local machine config.

pub mod chain;
pub mod config;
pub mod container;
pub mod project;

pub use chain::{
    ChainEdge, ChainNode, ChainNodeKind, ChainSpec, ChainVersion, DataOpStep, PipelineRef, RunState,
    TriggerKind, TriggerSpec,
};
pub use config::{InstalledApp, LocalConfig};
pub use container::{ContainerInfo, ContainerState, ExecutorKind, ImageInfo, VolumeStats, kitchen_app_images};
pub use project::{DataType, FileRecord, ProjectManifest, ProjectPaths, scaffold_project};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    TomlDe(#[from] toml::de::Error),
    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type ModelResult<T> = Result<T, ModelError>;
