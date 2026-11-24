use clap::{Args, Subcommand};

use super::{Connection, block_on};

#[derive(Args, Debug)]
pub struct DbArgs {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand, Debug)]
enum Action {
    /// Bring the database's schema to this version (safe to repeat)
    Migrate {
        #[command(flatten)]
        connection: Connection,
    },
}

pub fn run(args: DbArgs) -> anyhow::Result<()> {
    match args.action {
        Action::Migrate { connection } => block_on(async move {
            connection.connect(1).await?.migrate().await?;
            println!("database schema is current");
            Ok(())
        }),
    }
}
