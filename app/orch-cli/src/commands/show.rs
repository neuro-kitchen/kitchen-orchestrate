//! What orch knows: runs, chains, artifacts, review flags. Printed as JSON lines, for people
//! (`| jq`) and programs alike; the web app reads the same records.

use clap::{Args, Subcommand};
use orch::core::RunState;
use orch_db::RunFilter;

use super::{Connection, block_on, print_json};

#[derive(Args, Debug)]
pub struct RunsArgs {
    #[command(flatten)]
    connection: Connection,
    #[command(subcommand)]
    action: RunsAction,
}

#[derive(Subcommand, Debug)]
enum RunsAction {
    /// Runs, newest first
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        chain: Option<i64>,
        /// queued, running, succeeded, failed, reused or cancelled
        #[arg(long, value_parser = parse_state)]
        state: Option<RunState>,
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
    /// One run, with what it gave
    Show { id: i64 },
    /// Stop a queued or running run
    Cancel { id: i64 },
    /// Queue a failed or cancelled run again
    Retry { id: i64 },
}

fn parse_state(text: &str) -> Result<RunState, String> {
    RunState::parse(text).map_err(|e| e.to_string())
}

pub fn runs(args: RunsArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        match args.action {
            RunsAction::List { project, chain, state, limit } => {
                db.runs(&RunFilter { project, chain, state, limit }).await?.iter().try_for_each(print_json)
            }
            RunsAction::Show { id } => {
                let run = db.run(id).await?;
                let outputs = db.run_outputs(id).await?;
                print_json(&serde_json::json!({ "run": run, "outputs": outputs }))
            }
            RunsAction::Cancel { id } => print_json(&db.cancel(id).await?),
            RunsAction::Retry { id } => {
                let run = db.retry(id).await?;
                print_json(&run)
            }
        }
    })
}

#[derive(Args, Debug)]
pub struct ChainsArgs {
    #[command(flatten)]
    connection: Connection,
    project: String,
    /// One chain, with its runs and their outputs
    #[arg(long)]
    id: Option<i64>,
    #[arg(long, default_value_t = 50)]
    limit: i64,
}

pub fn chains(args: ChainsArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        match args.id {
            Some(id) => {
                let chain = db.chain(id).await?;
                let runs = db.chain_runs(id).await?;
                print_json(&serde_json::json!({ "chain": chain, "runs": runs }))
            }
            None => db.chains(&args.project, args.limit).await?.iter().try_for_each(print_json),
        }
    })
}

#[derive(Args, Debug)]
pub struct ArtifactsArgs {
    #[command(flatten)]
    connection: Connection,
    project: String,
    /// Only this kind (family/format)
    #[arg(long)]
    kind: Option<String>,
    #[arg(long, default_value_t = 50)]
    limit: i64,
}

pub fn artifacts(args: ArtifactsArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        db.artifacts(&args.project, args.kind.as_deref(), args.limit).await?.iter().try_for_each(print_json)
    })
}

#[derive(Args, Debug)]
pub struct ReviewArgs {
    #[command(flatten)]
    connection: Connection,
    #[command(subcommand)]
    action: ReviewAction,
}

#[derive(Subcommand, Debug)]
enum ReviewAction {
    /// What tools asked people to look at (open ones, unless --all)
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Mark a flag looked at
    Resolve { id: i64 },
}

pub fn review(args: ReviewArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(1).await?;
        match args.action {
            ReviewAction::List { project, all } => {
                db.review_flags(project.as_deref(), all).await?.iter().try_for_each(print_json)
            }
            ReviewAction::Resolve { id } => Ok(db.resolve_flag(id).await?),
        }
    })
}
