//! The long-running commands: `orch conduct` and `orch worker`. Each runs until stopped (Ctrl-C,
//! or the container's stop signal); a run cut short is taken back when its lease passes.

use std::time::Duration;

use clap::Args;
use orch_runner::{Conductor, ConductorConfig, Worker, WorkerConfig};

use super::{Connection, StoreArg, block_on};

#[derive(Args, Debug)]
pub struct ConductArgs {
    #[command(flatten)]
    connection: Connection,
    /// Seconds between scans of the watched folders
    #[arg(long, default_value_t = 5)]
    scan_every: u64,
}

#[derive(Args, Debug)]
pub struct WorkerArgs {
    #[command(flatten)]
    connection: Connection,
    #[command(flatten)]
    store: StoreArg,
    /// This worker's name in the runs it holds (default: the host's name)
    #[arg(long, env = "ORCH_WORKER")]
    name: Option<String>,
    /// Only runs of these tools (comma separated; default: any)
    #[arg(long, value_delimiter = ',')]
    tools: Vec<String>,
    /// Runs carried out at the same time (each holds its own tool process)
    #[arg(long, default_value_t = 1)]
    slots: u32,
    /// Seconds a run stays this worker's without a heartbeat
    #[arg(long, default_value_t = 120)]
    lease: u64,
}

pub fn conduct(args: ConductArgs) -> anyhow::Result<()> {
    block_on(async move {
        let db = args.connection.connect(4).await?;
        let config = ConductorConfig { scan_every: Duration::from_secs(args.scan_every.max(1)), ..Default::default() };
        tokio::select! {
            result = Conductor::new(db, config).run() => Ok(result?),
            _ = tokio::signal::ctrl_c() => Ok(()),
        }
    })
}

pub fn worker(args: WorkerArgs) -> anyhow::Result<()> {
    let store = args.store.open()?;
    let name = args
        .name
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| format!("worker-{}", std::process::id()));
    block_on(async move {
        // Each slot: one connection to listen, one for its run's heartbeat, one for the rest
        let db = args.connection.connect(3 * args.slots.max(1)).await?;
        let mut slots = tokio::task::JoinSet::new();
        for slot in 0..args.slots.max(1) {
            let mut config = WorkerConfig::new(if args.slots > 1 { format!("{name}/{slot}") } else { name.clone() });
            config.lease = Duration::from_secs(args.lease.max(10));
            config.tools = (!args.tools.is_empty()).then(|| args.tools.clone());
            slots.spawn(Worker::new(db.clone(), store.clone(), config).run());
        }
        tokio::select! {
            Some(ended) = slots.join_next() => Ok(ended??),
            _ = tokio::signal::ctrl_c() => Ok(()),
        }
    })
}
