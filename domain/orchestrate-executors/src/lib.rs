//! Pluggable execution backends (`Kiri` / `Docker` OCI containers, `LocalNative`, `Slurm +
//! Apptainer`, `AwsBatch`) plus container lifecycle management (`list`, `start`, `stop`, `restart`,
//! `remove`, `pull`).

use std::path::Path;
use std::process::Command;

use orchestrate_model::{ContainerInfo, ContainerState, ExecutorKind, ImageInfo, kitchen_app_images};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExecutorError {
    #[error("container runtime ({0}) is not available on PATH")]
    Unavailable(String),
    #[error("execution failed: {0}")]
    Failed(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type ExecutorResult<T> = Result<T, ExecutorError>;

/// Live engine status shown in the Kiri-inspired bottom-left Engine Card.
#[derive(Debug, Clone)]
pub struct EngineStatus {
    pub kind: ExecutorKind,
    pub available: bool,
    pub running_containers: usize,
    pub total_containers: usize,
    pub summary: String,
}

/// Checks if a container CLI (`docker` or `kiri`) is installed on `PATH`.
pub fn detect_container_cli(kind: ExecutorKind) -> Option<&'static str> {
    let bin = match kind {
        ExecutorKind::KiriOci => "kiri",
        ExecutorKind::DockerOci => "docker",
        _ => return None,
    };
    Command::new(bin).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| bin)
}

/// Generates the exact dispatch command preview shown in the Workflow inspector for any node.
pub fn preview_dispatch(
    kind: ExecutorKind,
    app: &str,
    image: &str,
    store_dir: &Path,
    requires_gpu: bool,
    ram_gb: u32,
) -> String {
    match kind {
        ExecutorKind::DockerOci => format!(
            "docker run --rm {}--memory={ram_gb}g \\\n  -v {}:/store:rw \\\n  {image} serve-stdio",
            if requires_gpu { "--gpus all " } else { "" },
            store_dir.display(),
        ),
        ExecutorKind::KiriOci => format!(
            "kiri run --rm {}--memory={ram_gb}g \\\n  -v {}:/store:rw \\\n  {image} serve-stdio",
            if requires_gpu { "--gpus all " } else { "" },
            store_dir.display(),
        ),
        ExecutorKind::LocalNative => format!(
            "{app}-cli serve-stdio --store {} {}",
            store_dir.display(),
            if requires_gpu { "--compute cuda" } else { "--compute cpu" }
        ),
        ExecutorKind::SlurmApptainer => format!(
            "#SBATCH --job-name={app}\n#SBATCH --mem={ram_gb}G{}\napptainer exec {}--bind {}:/store \\\n  docker://{image} run",
            if requires_gpu { "\n#SBATCH --gres=gpu:a100:1" } else { "" },
            if requires_gpu { "--nv " } else { "" },
            store_dir.display(),
        ),
        ExecutorKind::AwsBatch => format!(
            "aws batch submit-job --job-name {app} \\\n  --container-overrides image={image},memory={}MiB",
            ram_gb * 1024
        ),
    }
}

/// Lists live neuro-kitchen containers from `docker`/`kiri` if available, falling back to an empty
/// list when the daemon is not running.
pub fn list_containers(kind: ExecutorKind) -> Vec<ContainerInfo> {
    let cli = match kind {
        ExecutorKind::KiriOci => detect_container_cli(ExecutorKind::KiriOci).or_else(|| detect_container_cli(ExecutorKind::DockerOci)),
        ExecutorKind::DockerOci => detect_container_cli(ExecutorKind::DockerOci),
        _ => None,
    };
    let Some(bin) = cli else { return Vec::new() };
    let Ok(out) = Command::new(bin)
        .args(["ps", "-a", "--filter", "label=org.neuro-kitchen.app", "--format", "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.Status}}\t{{.Label \"org.neuro-kitchen.app\"}}\t{{.Label \"org.neuro-kitchen.project\"}}"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            let status_str = parts.get(3).copied().unwrap_or("");
            let state = if status_str.starts_with("Up") {
                ContainerState::Running
            } else if status_str.contains("Exited (0)") {
                ContainerState::Stopped
            } else {
                ContainerState::Failed
            };
            ContainerInfo {
                id: parts.first().copied().unwrap_or("").to_string(),
                name: parts.get(1).copied().unwrap_or("worker").to_string(),
                image: parts.get(2).copied().unwrap_or("").to_string(),
                uptime: status_str.to_string(),
                app: parts.get(4).copied().filter(|s| !s.is_empty()).unwrap_or("garnish").to_string(),
                project_name: parts.get(5).copied().filter(|s| !s.is_empty()).unwrap_or("default").to_string(),
                state,
                size_mb: 64,
                gpu_attached: false,
                mounted_volume: ".orchestrate/store".into(),
            }
        })
        .collect()
}

/// Lists neuro-kitchen OCI images and probes which ones are already pulled locally.
pub fn list_images(kind: ExecutorKind) -> Vec<ImageInfo> {
    let mut images = kitchen_app_images();
    let cli = match kind {
        ExecutorKind::KiriOci => detect_container_cli(ExecutorKind::KiriOci).or_else(|| detect_container_cli(ExecutorKind::DockerOci)),
        ExecutorKind::DockerOci => detect_container_cli(ExecutorKind::DockerOci),
        _ => None,
    };
    if let Some(bin) = cli
        && let Ok(out) = Command::new(bin).args(["images", "--format", "{{.Repository}}:{{.Tag}}"]).output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for img in &mut images {
            let full = format!("{}:{}", img.repository, img.tag);
            img.pulled = text.lines().any(|l| l.trim() == full);
        }
    }
    images
}

/// Probes the current engine status for the bottom-left Engine Card.
pub fn probe_engine(kind: ExecutorKind) -> EngineStatus {
    let containers = list_containers(kind);
    let running = containers.iter().filter(|c| matches!(c.state, ContainerState::Running | ContainerState::Warm)).count();
    let available = match kind {
        ExecutorKind::LocalNative => true,
        ExecutorKind::KiriOci => detect_container_cli(ExecutorKind::KiriOci).is_some() || detect_container_cli(ExecutorKind::DockerOci).is_some(),
        ExecutorKind::DockerOci => detect_container_cli(ExecutorKind::DockerOci).is_some(),
        ExecutorKind::SlurmApptainer => Command::new("sbatch").arg("--version").output().is_ok_and(|o| o.status.success()),
        ExecutorKind::AwsBatch => Command::new("aws").arg("--version").output().is_ok_and(|o| o.status.success()),
    };
    let summary = if available {
        format!("{} · {running}/{} containers active", kind.label(), containers.len())
    } else {
        format!("{} not detected on PATH (Local native fallback ready)", kind.label())
    };
    EngineStatus { kind, available, running_containers: running, total_containers: containers.len(), summary }
}
