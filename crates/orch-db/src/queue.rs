//! Runs as a queue. A run is enqueued (or, when a succeeded run has the same run key, recorded as
//! reused with that run's outputs), claimed by one worker at a time with `FOR UPDATE SKIP LOCKED`,
//! held by a lease the worker renews while the tool runs, and finished or failed under that lease.
//! A run whose lease passed (its worker died) is taken back by [`Db::requeue_expired`].
//!
//! Retries: a failure the worker calls retryable (the tool crashed, a file was busy) puts the run
//! back in the queue after a pause that grows with each attempt, until `max_attempts`; any other
//! fails it for good.

use std::time::Duration;

use orch_core::artifacts::RunKey;
use orch_core::tool::RunReport;
use orch_core::{ArtifactRecord, ReviewFlagRecord, RunInputRef, RunRecord, RunState};
use sqlx::types::Json;

use crate::error::is_unique_violation;
use crate::{Db, DbError, DbResult, artifacts, rows};

/// Seconds a retry waits, times the attempts made.
const RETRY_PAUSE_SECS: f64 = 30.0;

/// A run to add.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRun {
    pub project: String,
    pub chain: Option<i64>,
    pub step: Option<String>,
    pub tool: String,
    pub tool_version: String,
    pub operation: String,
    pub recipe: serde_json::Value,
    pub params: serde_json::Value,
    pub inputs: Vec<RunInputRef>,
    pub run_key: RunKey,
    pub max_attempts: i32,
}

/// Which runs to list.
#[derive(Debug, Clone, Default)]
pub struct RunFilter {
    pub project: Option<String>,
    pub chain: Option<i64>,
    pub state: Option<RunState>,
    /// At most this many, newest first (0: 100).
    pub limit: i64,
}

impl Db {
    /// Adds a run: queued, or reused when a run with the same key succeeded (its outputs become
    /// this run's, in this project, without running anything).
    pub async fn enqueue(&self, new: &NewRun) -> DbResult<RunRecord> {
        let mut tx = self.pool().begin().await?;
        let source: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM runs WHERE run_key = $1 AND state = 'succeeded' ORDER BY id DESC LIMIT 1",
        )
        .bind(new.run_key.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let state = if source.is_some() { RunState::Reused } else { RunState::Queued };
        let sql = format!(
            "INSERT INTO runs (project, chain, step, tool, tool_version, operation, recipe, params, inputs, run_key,
                               state, max_attempts, reused_from, started_at, finished_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                     CASE WHEN $13::bigint IS NULL THEN NULL ELSE now() END,
                     CASE WHEN $13::bigint IS NULL THEN NULL ELSE now() END)
             RETURNING {}",
            rows::RUN
        );
        let inserted = sqlx::query(&sql)
            .bind(&new.project)
            .bind(new.chain)
            .bind(&new.step)
            .bind(&new.tool)
            .bind(&new.tool_version)
            .bind(&new.operation)
            .bind(Json(&new.recipe))
            .bind(Json(&new.params))
            .bind(Json(&new.inputs))
            .bind(new.run_key.as_str())
            .bind(state.as_str())
            .bind(new.max_attempts.max(1))
            .bind(source)
            .fetch_one(&mut *tx)
            .await;
        let row = match inserted {
            Ok(row) => row,
            Err(e) if is_unique_violation(&e) => {
                let step = new.step.as_deref().unwrap_or("?");
                return Err(DbError::Exists { what: "run of step", key: format!("{step} in chain {:?}", new.chain) });
            }
            Err(e) => return Err(e.into()),
        };
        let run = rows::run(&row)?;
        if let Some(source) = source {
            // The source's outputs, recorded in this project too (the bytes are the same)
            sqlx::query(
                "INSERT INTO artifacts (project, id, kind, location, bytes, files, origin)
                 SELECT $1, a.id, a.kind, a.location, a.bytes, a.files, a.origin
                 FROM run_outputs o JOIN artifacts a ON a.project = o.project AND a.id = o.artifact
                 WHERE o.run = $2
                 ON CONFLICT (project, id) DO NOTHING",
            )
            .bind(&new.project)
            .bind(source)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO run_outputs (run, port, project, artifact)
                 SELECT $1, port, $2, artifact FROM run_outputs WHERE run = $3",
            )
            .bind(run.id)
            .bind(&new.project)
            .bind(source)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(run)
    }

    /// Takes the oldest ready run for `worker`, held for `lease`; only runs of `tools` when given
    /// (a worker without a GPU leaves the GPU tools to others).
    pub async fn claim(&self, worker: &str, lease: Duration, tools: Option<&[String]>) -> DbResult<Option<RunRecord>> {
        let sql = format!(
            "UPDATE runs SET state = 'running', worker = $1, attempts = attempts + 1, started_at = now(),
                             not_before = NULL, lease_until = now() + make_interval(secs => $2)
             WHERE id = (
                 SELECT id FROM runs
                 WHERE state = 'queued' AND (not_before IS NULL OR not_before <= now())
                   AND ($3::text[] IS NULL OR tool = ANY($3))
                 ORDER BY id
                 FOR UPDATE SKIP LOCKED
                 LIMIT 1)
             RETURNING {}",
            rows::RUN
        );
        let row = sqlx::query(&sql)
            .bind(worker)
            .bind(lease.as_secs_f64())
            .bind(tools.map(<[String]>::to_vec))
            .fetch_optional(self.pool())
            .await?;
        row.map(|r| rows::run(&r)).transpose()
    }

    /// Renews `worker`'s lease on `run`; false when the run is no longer its own (taken back, or
    /// cancelled): the worker stops and drops what it made.
    pub async fn heartbeat(&self, run: i64, worker: &str, lease: Duration) -> DbResult<bool> {
        let done = sqlx::query(
            "UPDATE runs SET lease_until = now() + make_interval(secs => $3)
             WHERE id = $1 AND worker = $2 AND state = 'running'",
        )
        .bind(run)
        .bind(worker)
        .bind(lease.as_secs_f64())
        .execute(self.pool())
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Finishes `run`: its outputs recorded (each on its port), what the tool flagged for review
    /// recorded, the run succeeded. All or nothing, and only while `worker` holds it.
    pub async fn finish(
        &self,
        run: i64,
        worker: &str,
        outputs: &[(String, ArtifactRecord)],
        report: &RunReport,
    ) -> DbResult<RunRecord> {
        let mut tx = self.pool().begin().await?;
        let sql = format!(
            "UPDATE runs SET state = 'succeeded', report = $3, error = NULL, finished_at = now(), lease_until = NULL
             WHERE id = $1 AND worker = $2 AND state = 'running'
             RETURNING {}",
            rows::RUN
        );
        let row = sqlx::query(&sql).bind(run).bind(worker).bind(Json(report)).fetch_optional(&mut *tx).await?;
        let Some(row) = row else {
            return Err(DbError::LeaseLost(run));
        };
        let record = rows::run(&row)?;
        for (port, artifact) in outputs {
            artifacts::insert(artifact).execute(&mut *tx).await?;
            sqlx::query(
                "INSERT INTO run_outputs (run, port, project, artifact) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
            )
            .bind(run)
            .bind(port)
            .bind(&artifact.project)
            .bind(artifact.id.as_str())
            .execute(&mut *tx)
            .await?;
        }
        for flag in &report.review {
            sqlx::query("INSERT INTO review_flags (run, output, reason) VALUES ($1, $2, $3)")
                .bind(run)
                .bind(&flag.output)
                .bind(&flag.reason)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(record)
    }

    /// Fails `run`'s current attempt: back to the queue after a pause when `retryable` and
    /// attempts remain, failed for good otherwise. Only while `worker` holds it.
    pub async fn fail(&self, run: i64, worker: &str, error: &str, retryable: bool) -> DbResult<RunRecord> {
        let sql = format!(
            "UPDATE runs SET
                 state = CASE WHEN $4 AND attempts < max_attempts THEN 'queued' ELSE 'failed' END,
                 not_before = CASE WHEN $4 AND attempts < max_attempts
                                   THEN now() + make_interval(secs => $5 * attempts) END,
                 finished_at = CASE WHEN $4 AND attempts < max_attempts THEN NULL ELSE now() END,
                 error = $3, worker = NULL, lease_until = NULL
             WHERE id = $1 AND worker = $2 AND state = 'running'
             RETURNING {}",
            rows::RUN
        );
        let row = sqlx::query(&sql)
            .bind(run)
            .bind(worker)
            .bind(error)
            .bind(retryable)
            .bind(RETRY_PAUSE_SECS)
            .fetch_optional(self.pool())
            .await?;
        row.map_or(Err(DbError::LeaseLost(run)), |r| rows::run(&r))
    }

    /// Takes back the runs whose lease passed (their worker stopped renewing it): queued again
    /// while attempts remain, failed otherwise. Returns them.
    pub async fn requeue_expired(&self) -> DbResult<Vec<RunRecord>> {
        let sql = format!(
            "UPDATE runs SET
                 state = CASE WHEN attempts < max_attempts THEN 'queued' ELSE 'failed' END,
                 finished_at = CASE WHEN attempts < max_attempts THEN NULL ELSE now() END,
                 error = 'worker ' || coalesce(worker, '?') || ' stopped renewing its lease',
                 worker = NULL, lease_until = NULL
             WHERE state = 'running' AND lease_until < now()
             RETURNING {}",
            rows::RUN
        );
        sqlx::query(&sql).fetch_all(self.pool()).await?.iter().map(rows::run).collect()
    }

    /// Cancels a queued or running run (a worker running it loses its lease).
    pub async fn cancel(&self, run: i64) -> DbResult<RunRecord> {
        let sql = format!(
            "UPDATE runs SET state = 'cancelled', finished_at = now(), worker = NULL, lease_until = NULL
             WHERE id = $1 AND state IN ('queued', 'running')
             RETURNING {}",
            rows::RUN
        );
        let row = sqlx::query(&sql).bind(run).fetch_optional(self.pool()).await?;
        row.map_or_else(
            || Err(DbError::NotFound { what: "queued or running run", key: run.to_string() }),
            |r| rows::run(&r),
        )
    }

    /// Queues a failed or cancelled run again, as a new run with the same tool, operation and
    /// inputs; its chain is open again.
    pub async fn retry(&self, run: i64) -> DbResult<RunRecord> {
        let mut tx = self.pool().begin().await?;
        let sql = format!(
            "INSERT INTO runs (project, chain, step, tool, tool_version, operation, recipe, params, inputs, run_key,
                               state, max_attempts)
             SELECT project, chain, step, tool, tool_version, operation, recipe, params, inputs, run_key,
                    'queued', max_attempts
             FROM runs WHERE id = $1 AND state IN ('failed', 'cancelled')
             RETURNING {}",
            rows::RUN
        );
        let row = match sqlx::query(&sql).bind(run).fetch_optional(&mut *tx).await {
            Ok(Some(row)) => row,
            Ok(None) => return Err(DbError::NotFound { what: "failed or cancelled run", key: run.to_string() }),
            Err(e) if is_unique_violation(&e) => {
                return Err(DbError::Exists { what: "live run of the same step as run", key: run.to_string() });
            }
            Err(e) => return Err(e.into()),
        };
        let record = rows::run(&row)?;
        if let Some(chain) = record.chain {
            sqlx::query("UPDATE chains SET state = 'open', finished_at = NULL WHERE id = $1")
                .bind(chain)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(record)
    }

    pub async fn run(&self, id: i64) -> DbResult<RunRecord> {
        let sql = format!("SELECT {} FROM runs WHERE id = $1", rows::RUN);
        let row = sqlx::query(&sql).bind(id).fetch_optional(self.pool()).await?;
        row.map_or_else(|| Err(DbError::NotFound { what: "run", key: id.to_string() }), |r| rows::run(&r))
    }

    pub async fn runs(&self, filter: &RunFilter) -> DbResult<Vec<RunRecord>> {
        let sql = format!(
            "SELECT {} FROM runs
             WHERE ($1::text IS NULL OR project = $1) AND ($2::bigint IS NULL OR chain = $2)
               AND ($3::text IS NULL OR state = $3)
             ORDER BY id DESC LIMIT $4",
            rows::RUN
        );
        let found = sqlx::query(&sql)
            .bind(&filter.project)
            .bind(filter.chain)
            .bind(filter.state.map(|s| s.as_str()))
            .bind(if filter.limit > 0 { filter.limit } else { 100 })
            .fetch_all(self.pool())
            .await?;
        found.iter().map(rows::run).collect()
    }

    /// What tools asked people to look at, newest first: in one project or all, open ones only
    /// unless `all`.
    pub async fn review_flags(&self, project: Option<&str>, all: bool) -> DbResult<Vec<ReviewFlagRecord>> {
        let sql = format!(
            "SELECT {} FROM review_flags f
             WHERE (NOT f.resolved OR $2)
               AND ($1::text IS NULL OR EXISTS (SELECT 1 FROM runs r WHERE r.id = f.run AND r.project = $1))
             ORDER BY f.id DESC",
            rows::REVIEW_FLAG
        );
        let found = sqlx::query(&sql).bind(project).bind(all).fetch_all(self.pool()).await?;
        found.iter().map(rows::review_flag).collect()
    }

    pub async fn resolve_flag(&self, id: i64) -> DbResult<()> {
        let done =
            sqlx::query("UPDATE review_flags SET resolved = true WHERE id = $1").bind(id).execute(self.pool()).await?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound { what: "review flag", key: id.to_string() });
        }
        Ok(())
    }
}
