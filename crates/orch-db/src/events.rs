//! `LISTEN orch_runs`: a trigger announces every new run and every change of a run's state
//! (migrations/0001_init.sql). Workers wake on queued runs, the conductor on finished ones.
//!
//! Notifications are wake-ups, not a log: one sent while the connection was down is lost (the
//! listener reconnects by itself). So every listener also looks at the database on a timer.

use orch_core::RunState;
use sqlx::postgres::PgListener;

use crate::{Db, DbError, DbResult};

/// The channel the trigger notifies.
pub const CHANNEL: &str = "orch_runs";

/// A new run, or a run whose state changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunEvent {
    pub run: i64,
    pub state: RunState,
    pub chain: Option<i64>,
}

#[derive(serde::Deserialize)]
struct Payload {
    id: i64,
    state: String,
    chain: Option<i64>,
}

/// A connection listening on [`CHANNEL`].
pub struct Events {
    listener: PgListener,
}

impl Db {
    pub async fn events(&self) -> DbResult<Events> {
        let mut listener = PgListener::connect_with(self.pool()).await?;
        listener.listen(CHANNEL).await?;
        Ok(Events { listener })
    }
}

impl Events {
    /// The next event (waits for it).
    pub async fn next(&mut self) -> DbResult<RunEvent> {
        let notification = self.listener.recv().await?;
        let payload: Payload = serde_json::from_str(notification.payload())
            .map_err(|e| DbError::Invalid(format!("{CHANNEL} payload {:?}: {e}", notification.payload())))?;
        Ok(RunEvent { run: payload.id, state: RunState::parse(&payload.state)?, chain: payload.chain })
    }
}
