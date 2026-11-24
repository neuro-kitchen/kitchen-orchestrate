use clap::{Args, Subcommand};

use super::{Connection, block_on, print_json};

#[derive(Args, Debug)]
pub struct ProjectArgs {
    #[command(flatten)]
    connection: Connection,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand, Debug)]
enum Action {
    /// Create a project
    New {
        /// Lowercase letters, digits, '-' and '_'
        name: String,
        #[arg(long, default_value = "")]
        description: String,
    },
    /// List the projects (JSON lines)
    List,
}

pub fn run(args: ProjectArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        match args.action {
            Action::New { name, description } => print_json(&db.create_project(&name, &description).await?),
            Action::List => db.projects().await?.iter().try_for_each(print_json),
        }
    })
}
