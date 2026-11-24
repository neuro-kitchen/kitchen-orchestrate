//! `orch`: a thin command line over the library. Each command lives in its own module with its
//! own arguments (`commands/`); this file only parses, dispatches, and ends the process.

use clap::{Parser, Subcommand};
use orch_cli::commands;

#[derive(Parser, Debug)]
#[command(
    name = "orch",
    version,
    about = "The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance"
)]
struct Cli {
    /// Show debug logs
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// What this build can do: version, document formats
    Doctor,
    /// The database: bring its schema to this version
    Db(commands::db::DbArgs),
    /// Create or list projects
    Project(commands::project::ProjectArgs),
    /// Register the tools orch runs (headless, over the tool protocol)
    Tool(commands::tool::ToolArgs),
    /// Add, list, enable or disable a project's pipelines
    Pipeline(commands::pipeline::PipelineArgs),
    /// Check a pipeline spec's format, or print its JSON Schema
    Spec(commands::spec::SpecArgs),
    /// Add data by hand, as a watch would, and start its pipelines
    Ingest(commands::ingest::IngestArgs),
    /// Watch the pipelines' folders and plan their runs (runs until stopped)
    Conduct(commands::daemon::ConductArgs),
    /// Carry out queued runs (runs until stopped; start as many as the machines allow)
    Worker(commands::daemon::WorkerArgs),
    /// List, show, cancel or retry runs
    Runs(commands::show::RunsArgs),
    /// A project's chains (one pipeline on one triggering artifact)
    Chains(commands::show::ChainsArgs),
    /// A project's artifacts
    Artifacts(commands::show::ArtifactsArgs),
    /// What tools asked people to look at
    Review(commands::show::ReviewArgs),
    /// Create, show or change a session document
    Session(commands::session::SessionArgs),
    /// Serve a demo tool over the tool protocol (`orch tool add -- orch demo-tool`)
    DemoTool,
    /// Serve the agents' tools (Model Context Protocol) over stdin/stdout
    Mcp,
}

fn main() {
    orch::init();
    let cli = Cli::parse();
    let level = if cli.verbose { tracing::Level::DEBUG } else { tracing::Level::INFO };
    tracing_subscriber::fmt().with_max_level(level).with_writer(std::io::stderr).init();

    let result = match cli.command {
        Command::Doctor => commands::doctor::run(),
        Command::Db(args) => commands::db::run(args),
        Command::Project(args) => commands::project::run(args),
        Command::Tool(args) => commands::tool::run(args),
        Command::Pipeline(args) => commands::pipeline::run(args),
        Command::Spec(args) => commands::spec::run(args),
        Command::Ingest(args) => commands::ingest::run(args),
        Command::Conduct(args) => commands::daemon::conduct(args),
        Command::Worker(args) => commands::daemon::worker(args),
        Command::Runs(args) => commands::show::runs(args),
        Command::Chains(args) => commands::show::chains(args),
        Command::Artifacts(args) => commands::show::artifacts(args),
        Command::Review(args) => commands::show::review(args),
        Command::Session(args) => commands::session::run(args),
        Command::DemoTool => Ok(orch::core::tool::serve_stdio(&orch_runner::demo::DemoTool)?),
        Command::Mcp => commands::mcp(),
    };
    let status = match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    };
    std::process::exit(status);
}
