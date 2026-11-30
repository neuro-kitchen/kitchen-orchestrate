//! Machine-level configuration (`orchestrate.toml`): installed neuro-kitchen desktop apps,
//! known project folders, active container runtime (Kiri / Docker / Local), and rustic defaults.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{ExecutorKind, ModelResult};

/// One neuro-kitchen app that may be installed locally on the user's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApp {
    pub id: String,
    pub label: String,
    pub binary: String,
    pub installed: bool,
    #[serde(default)]
    pub resolved_path: Option<PathBuf>,
}

/// Global user configuration stored at `~/.config/kitchen-orchestrate/orchestrate.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalConfig {
    #[serde(default)]
    pub default_executor: ExecutorKind,
    #[serde(default)]
    pub known_projects: Vec<PathBuf>,
    #[serde(default)]
    pub apps: Vec<InstalledApp>,
    #[serde(default)]
    pub default_rustic_repo: Option<String>,
}

impl Default for LocalConfig {
    fn default() -> Self {
        Self {
            default_executor: ExecutorKind::DockerOci,
            known_projects: Vec::new(),
            apps: vec![
                InstalledApp {
                    id: "dsp-kitchen".into(),
                    label: "dsp-kitchen".into(),
                    binary: "dspk-app".into(),
                    installed: false,
                    resolved_path: None,
                },
                InstalledApp {
                    id: "lucem".into(),
                    label: "lucem".into(),
                    binary: "lucem-app".into(),
                    installed: false,
                    resolved_path: None,
                },
                InstalledApp {
                    id: "garnish".into(),
                    label: "garnish".into(),
                    binary: "garnish-app".into(),
                    installed: false,
                    resolved_path: None,
                },
                InstalledApp {
                    id: "neuro-convert".into(),
                    label: "neuro-convert".into(),
                    binary: "neuro-convert".into(),
                    installed: false,
                    resolved_path: None,
                },
            ],
            default_rustic_repo: None,
        }
    }
}

impl LocalConfig {
    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> ModelResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn is_app_installed(&self, app_id: &str) -> bool {
        self.apps.iter().any(|a| a.id == app_id && a.installed)
    }

    pub fn register_project(&mut self, dir: PathBuf) {
        if !self.known_projects.contains(&dir) {
            self.known_projects.insert(0, dir);
        }
    }
}
