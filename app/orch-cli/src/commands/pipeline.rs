use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::{Args, Subcommand};

use super::spec::read;
use super::{Connection, block_on, print_json};

#[derive(Args, Debug)]
pub struct PipelineArgs {
    #[command(flatten)]
    connection: Connection,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand, Debug)]
enum Action {
    /// Add a pipeline to a project, or replace it: its wiring is checked against the registered
    /// tools first
    Add {
        project: String,
        /// The spec (.toml or .json)
        spec: PathBuf,
        /// Its name (default: the file's name without extension)
        #[arg(long)]
        name: Option<String>,
        /// Added, but not watched or started until enabled
        #[arg(long)]
        disabled: bool,
    },
    /// The pipelines of a project, or of all (JSON lines)
    List {
        project: Option<String>,
    },
    Enable {
        project: String,
        name: String,
    },
    Disable {
        project: String,
        name: String,
    },
}

pub fn run(args: PipelineArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        match args.action {
            Action::Add { project, spec: path, name, disabled } => {
                let spec = read(&path)?;
                let tools: BTreeMap<_, _> =
                    db.tools().await?.into_iter().map(|tool| (tool.name.clone(), tool.description)).collect();
                let operations = orch::pipeline::validate(&spec, &tools)?;
                let name = match name {
                    Some(name) => name,
                    None => path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| anyhow::anyhow!("{}: give the pipeline a --name", path.display()))?
                        .to_string(),
                };
                db.put_pipeline(&project, &name, &serde_json::to_value(&spec)?, !disabled).await?;
                let order: Vec<String> =
                    spec.order()?.iter().map(|s| format!("{} ({}.{})", s.id, s.tool, operations[&s.id].name)).collect();
                println!("{project}/{name}: {}", order.join(" → "));
                Ok(())
            }
            Action::List { project } => db.pipelines(project.as_deref(), false).await?.iter().try_for_each(print_json),
            Action::Enable { project, name } => Ok(db.set_pipeline_enabled(&project, &name, true).await?),
            Action::Disable { project, name } => Ok(db.set_pipeline_enabled(&project, &name, false).await?),
        }
    })
}
