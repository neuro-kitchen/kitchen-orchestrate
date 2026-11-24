use std::path::PathBuf;

use clap::Args;
use orch::core::artifacts::ArtifactKind;

use super::{Connection, block_on, print_json};

#[derive(Args, Debug)]
pub struct IngestArgs {
    #[command(flatten)]
    connection: Connection,
    project: String,
    /// A file or a store (folder), recorded where it is
    path: PathBuf,
    /// Its kind (family/format: raw/spikeglx, zarr/ome, table/parquet)
    #[arg(long)]
    kind: ArtifactKind,
    /// Start only this pipeline (default: every enabled pipeline whose trigger takes the kind)
    #[arg(long)]
    pipeline: Option<String>,
    /// Record it without starting anything
    #[arg(long, conflicts_with = "pipeline")]
    no_start: bool,
}

/// Adds data by hand, as a watch would; prints the artifact and the chains it started.
pub fn run(args: IngestArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(2).await?;
        let artifact = orch_runner::ingest(&db, &args.project, &args.path, &args.kind, "manual").await?;
        print_json(&artifact)?;
        if !args.no_start {
            for chain in orch_runner::start_chains(&db, &artifact, args.pipeline.as_deref()).await? {
                print_json(&chain)?;
            }
        }
        Ok(())
    })
}
