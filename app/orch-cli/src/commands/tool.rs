use clap::{Args, Subcommand};
use orch::core::tool::ToolClient;
use orch::core::{ToolCommand, ToolEntry, now_unix};

use super::{Connection, block_on, print_json};

#[derive(Args, Debug)]
pub struct ToolArgs {
    #[command(flatten)]
    connection: Connection,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand, Debug)]
enum Action {
    /// Register a tool: start it once, read what it does (describe), keep how to start it.
    /// e.g. `orch tool add -- dspk tool serve`, or a container:
    /// `orch tool add --image ghcr.io/neuro-kitchen/dspk:0.0.14 -- podman run --rm -i -v /data:/data ghcr.io/neuro-kitchen/dspk:0.0.14 tool serve`
    Add {
        /// The image it runs in, recorded in provenance and run keys
        #[arg(long)]
        image: Option<String>,
        /// The command that starts it serving the tool protocol on stdin/stdout
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// List the registered tools and their operations
    List,
    /// A tool's full description (JSON)
    Show { name: String },
}

pub fn run(args: ToolArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        match args.action {
            Action::Add { image, command } => {
                let command = ToolCommand::from_words(&command)?;
                let started = command.clone();
                let description = tokio::task::spawn_blocking(move || {
                    ToolClient::start(&started.program, &started.args()).map(|client| client.description().clone())
                })
                .await?
                .map_err(anyhow::Error::msg)?;
                let entry = ToolEntry {
                    name: description.name.clone(),
                    version: description.version.clone(),
                    command,
                    image,
                    description,
                    registered_unix: now_unix(),
                };
                db.put_tool(&entry).await?;
                let operations: Vec<&str> = entry.description.operations.iter().map(|o| o.name.as_str()).collect();
                println!("{} {}: {}", entry.name, entry.version, operations.join(", "));
                Ok(())
            }
            Action::List => {
                for tool in db.tools().await? {
                    for op in &tool.description.operations {
                        let inputs: Vec<String> = op
                            .inputs
                            .iter()
                            .map(|p| {
                                let accepts: Vec<&str> = p.accepts.iter().map(|a| a.as_str()).collect();
                                format!("{}: {}", p.name, accepts.join("|"))
                            })
                            .collect();
                        let outputs: Vec<String> =
                            op.outputs.iter().map(|p| format!("{}: {}", p.name, p.kind)).collect();
                        println!(
                            "{} {} {}({}) -> {}",
                            tool.name,
                            tool.version,
                            op.name,
                            inputs.join(", "),
                            outputs.join(", ")
                        );
                    }
                }
                Ok(())
            }
            Action::Show { name } => print_json(&db.tool(&name).await?),
        }
    })
}
