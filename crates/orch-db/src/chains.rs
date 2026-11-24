//! Chains: one pipeline carried out on one triggering artifact, and what its runs gave.

use orch_core::artifacts::{ArtifactId, ArtifactKind};
use orch_core::{ChainRecord, ChainState, RunRecord};
use sqlx::Row as _;

use crate::{Db, DbError, DbResult, rows};

/// An artifact a run gave on one of its output ports.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OutputRef {
    pub port: String,
    pub id: ArtifactId,
    pub kind: ArtifactKind,
}

/// A run of a chain with its outputs (none until it succeeded or was reused).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ChainRun {
    pub run: RunRecord,
    pub outputs: Vec<OutputRef>,
}

impl Db {
    /// Starts `pipeline` on `trigger`; none when that artifact already started it (seeing the same
    /// bytes again changes nothing).
    pub async fn open_chain(
        &self,
        project: &str,
        pipeline: &str,
        trigger: &ArtifactId,
    ) -> DbResult<Option<ChainRecord>> {
        let sql = format!(
            "INSERT INTO chains (project, pipeline, trigger) VALUES ($1, $2, $3)
             ON CONFLICT (project, pipeline, trigger) DO NOTHING RETURNING {}",
            rows::CHAIN
        );
        let row =
            sqlx::query(&sql).bind(project).bind(pipeline).bind(trigger.as_str()).fetch_optional(self.pool()).await?;
        row.map(|r| rows::chain(&r)).transpose()
    }

    pub async fn chain(&self, id: i64) -> DbResult<ChainRecord> {
        let sql = format!("SELECT {} FROM chains WHERE id = $1", rows::CHAIN);
        let row = sqlx::query(&sql).bind(id).fetch_optional(self.pool()).await?;
        row.map_or_else(|| Err(DbError::NotFound { what: "chain", key: id.to_string() }), |r| rows::chain(&r))
    }

    /// The chains with steps still to run, oldest first.
    pub async fn open_chains(&self) -> DbResult<Vec<ChainRecord>> {
        let sql = format!("SELECT {} FROM chains WHERE state = 'open' ORDER BY id", rows::CHAIN);
        sqlx::query(&sql).fetch_all(self.pool()).await?.iter().map(rows::chain).collect()
    }

    /// A project's chains, newest first.
    pub async fn chains(&self, project: &str, limit: i64) -> DbResult<Vec<ChainRecord>> {
        let sql = format!("SELECT {} FROM chains WHERE project = $1 ORDER BY id DESC LIMIT $2", rows::CHAIN);
        sqlx::query(&sql).bind(project).bind(limit).fetch_all(self.pool()).await?.iter().map(rows::chain).collect()
    }

    pub async fn set_chain_state(&self, id: i64, state: ChainState) -> DbResult<()> {
        sqlx::query(
            "UPDATE chains SET state = $2, finished_at = CASE WHEN $2 = 'open' THEN NULL ELSE now() END WHERE id = $1",
        )
        .bind(id)
        .bind(state.as_str())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Every run of a chain, in the order they were made, with what each gave.
    pub async fn chain_runs(&self, chain: i64) -> DbResult<Vec<ChainRun>> {
        let sql = format!("SELECT {} FROM runs WHERE chain = $1 ORDER BY id", rows::RUN);
        let runs: Vec<RunRecord> = sqlx::query(&sql)
            .bind(chain)
            .fetch_all(self.pool())
            .await?
            .iter()
            .map(rows::run)
            .collect::<DbResult<_>>()?;
        let outputs = sqlx::query(
            "SELECT o.run, o.port, o.artifact, a.kind FROM run_outputs o
             JOIN runs r ON r.id = o.run
             JOIN artifacts a ON a.project = o.project AND a.id = o.artifact
             WHERE r.chain = $1 ORDER BY o.run, o.port, o.artifact",
        )
        .bind(chain)
        .fetch_all(self.pool())
        .await?;
        let mut chain_runs: Vec<ChainRun> = runs.into_iter().map(|run| ChainRun { run, outputs: Vec::new() }).collect();
        for row in &outputs {
            let run: i64 = row.try_get("run")?;
            let output = output_ref(row)?;
            if let Some(entry) = chain_runs.iter_mut().find(|c| c.run.id == run) {
                entry.outputs.push(output);
            }
        }
        Ok(chain_runs)
    }

    /// What one run gave.
    pub async fn run_outputs(&self, run: i64) -> DbResult<Vec<OutputRef>> {
        let found = sqlx::query(
            "SELECT o.port, o.artifact, a.kind FROM run_outputs o
             JOIN artifacts a ON a.project = o.project AND a.id = o.artifact
             WHERE o.run = $1 ORDER BY o.port, o.artifact",
        )
        .bind(run)
        .fetch_all(self.pool())
        .await?;
        found.iter().map(output_ref).collect()
    }
}

fn output_ref(row: &sqlx::postgres::PgRow) -> DbResult<OutputRef> {
    Ok(OutputRef {
        port: row.try_get("port")?,
        id: rows::artifact_id(row.try_get("artifact")?)?,
        kind: ArtifactKind::parse(row.try_get("kind")?).map_err(|e| DbError::Invalid(e.to_string()))?,
    })
}
