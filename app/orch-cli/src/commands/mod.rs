//! One module per command, each with its own arguments.

pub mod daemon;
pub mod db;
pub mod doctor;
pub mod ingest;
pub mod pipeline;
pub mod project;
pub mod session;
pub mod show;
pub mod spec;
pub mod tool;

use std::path::PathBuf;

use clap::Args;
use orch_db::Db;

/// Where orch's database is.
#[derive(Args, Debug, Clone)]
pub struct Connection {
    /// The Postgres connection string (postgres://user:password@host/db)
    #[arg(long = "database", env = orch_db::DATABASE_URL, hide_env_values = true)]
    pub url: String,
}

impl Connection {
    pub async fn connect(&self, max_connections: u32) -> anyhow::Result<Db> {
        Db::connect(&self.url, max_connections)
            .await
            .map_err(|e| anyhow::anyhow!("{e} (is Postgres up? deploy/compose.yaml)"))
    }
}

/// Where orch's store is.
#[derive(Args, Debug, Clone)]
pub struct StoreArg {
    /// The store's folder (created when missing)
    #[arg(long = "store", env = "ORCH_STORE")]
    pub path: PathBuf,
}

impl StoreArg {
    pub fn open(&self) -> anyhow::Result<orch_store::Store> {
        Ok(orch_store::Store::open(&self.path)?)
    }
}

/// Runs `future` to its end on a runtime of its own: the commands are async, `main` is not.
pub fn block_on<F: Future<Output = anyhow::Result<()>>>(future: F) -> anyhow::Result<()> {
    tokio::runtime::Runtime::new()?.block_on(future)
}

/// Prints `value` as one line of JSON.
pub fn print_json(value: &impl serde::Serialize) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

/// `orch mcp`: the agents' tools over stdio until the client goes away.
pub fn mcp() -> anyhow::Result<()> {
    block_on(async { orch_mcp::serve_stdio().await.map_err(anyhow::Error::msg) })
}
