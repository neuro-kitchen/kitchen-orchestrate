//! What orch knows and is doing, in Postgres. The bytes of artifacts live in the store
//! (`orch-store`); this crate holds everything else, and is the only one that speaks SQL: nothing
//! above it names sqlx, so another database (an embedded one for a laptop) can come as another
//! implementation of the same calls.
//!
//! | Module | Holds |
//! |---|---|
//! | [`catalog`] | projects, registered tools, pipelines |
//! | [`artifacts`] | artifact records, and whether a found file is known |
//! | [`chains`] | a pipeline on one triggering artifact, and its runs with their outputs |
//! | [`queue`] | runs: enqueue (or reuse by run key), claim with a lease, heartbeat, finish, fail and retry |
//! | [`events`] | `LISTEN orch_runs`: new runs and state changes, announced by a trigger |
//!
//! Every write that must hold together is one transaction (a run's outputs and its state), and
//! every worker's write is guarded by its lease: a worker that lost its run cannot finish it.
//! The schema is `migrations/`, applied by [`Db::migrate`] (`orch db migrate`).

pub mod artifacts;
pub mod catalog;
pub mod chains;
mod error;
pub mod events;
pub mod queue;
mod rows;

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub use error::{DbError, DbResult};
pub use events::{Events, RunEvent};
pub use queue::{NewRun, RunFilter};

/// The connection string's environment variable (`postgres://user:password@host/db`).
pub const DATABASE_URL: &str = "ORCH_DATABASE_URL";

/// orch's database.
#[derive(Clone)]
pub struct Db {
    pool: PgPool,
}

impl Db {
    /// Connects (a pool of up to `max_connections`; workers need one each, plus one to listen).
    pub async fn connect(url: &str, max_connections: u32) -> DbResult<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(Duration::from_secs(10))
            .connect(url)
            .await?;
        Ok(Self { pool })
    }

    /// Brings the schema to this version (each migration once, in order, recorded in
    /// `_sqlx_migrations`).
    pub async fn migrate(&self) -> DbResult<()> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    pub(crate) fn pool(&self) -> &PgPool {
        &self.pool
    }
}
