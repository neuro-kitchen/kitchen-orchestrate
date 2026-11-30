//! Headless CLI for `kitchen-orchestrate` (`orchestrate init`, `run`, `backup`, `check`).

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use orchestrate_model::ExecutorKind;
use orchestrate_runtime::OrchestrateRuntime;

#[derive(Parser)]
#[command(name = "orchestrate", version, about = "Neuro-kitchen lab workflow & container orchestrator")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Initialize a new project folder with data/, outputs/, scripts/, and .orchestrate/catalog.db
    Init {
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Run a project's active chain headlessly
    Run {
        dir: PathBuf,
        #[arg(long, default_value = "docker")]
        executor: String,
        #[arg(long)]
        no_cache: bool,
    },
    /// Run an incremental rustic backup of a project's outputs
    Backup {
        dir: PathBuf,
        #[arg(long, default_value = ".orchestrate/backup-repo")]
        repo: String,
    },
    /// Check detected local apps and container engine status
    Check,
}

fn parse_exec(s: &str) -> ExecutorKind {
    match s.to_ascii_lowercase().as_str() {
        "kiri" => ExecutorKind::KiriOci,
        "local" => ExecutorKind::LocalNative,
        "slurm" => ExecutorKind::SlurmApptainer,
        "aws" => ExecutorKind::AwsBatch,
        _ => ExecutorKind::DockerOci,
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut rt = OrchestrateRuntime::open_default();

    match cli.cmd {
        Cmd::Init { dir, name } => {
            let label = name.unwrap_or_else(|| {
                dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Project".into())
            });
            let proj = rt.open_or_create_project(&dir, &label)?;
            println!("Initialized project '{}' at {}", proj.manifest.name, proj.paths.root.display());
            println!("  data/:   {}", proj.paths.data_dir.display());
            println!("  catalog: {}", proj.paths.catalog_db.display());
        }
        Cmd::Run { dir, executor, no_cache } => {
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Project".into());
            let proj = rt.open_or_create_project(&dir, &name)?;
            let report = rt.run_chain(&proj, parse_exec(&executor), !no_cache);
            println!("{}", report.log_text);
            println!("Result: {} ({} ms)", report.state.label(), report.duration_ms);
        }
        Cmd::Backup { dir, repo } => {
            let repo_path = dir.join(&repo);
            let out_dir = dir.join("outputs");
            match orchestrate_backup::run_backup(&repo_path, &out_dir, &["cli".into()], "orchestrate-local") {
                Ok(snap) => println!("Snapshot {} saved to {}", snap.snapshot_id, snap.repository),
                Err(e) => println!("Backup skipped: {e}"),
            }
        }
        Cmd::Check => {
            let status = rt.probe_engine(rt.config.default_executor);
            println!("Engine: {}", status.summary);
            println!("Installed neuro-kitchen apps:");
            for app in &rt.config.apps {
                println!("  - {:14} {}", app.label, if app.installed { "installed" } else { "not found" });
            }
        }
    }
    Ok(())
}
