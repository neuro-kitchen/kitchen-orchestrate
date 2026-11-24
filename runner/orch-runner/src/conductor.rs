//! The conductor: what turns new data into runs. One loop, woken by run events (`LISTEN
//! orch_runs`) and a timer:
//!
//! - every `scan_every`: the pipelines' watched folders are scanned; each stable new entry is
//!   ingested and starts its pipeline ([`crate::ingest`]);
//! - on a finished run (succeeded, reused, failed, cancelled): its chain is advanced
//!   ([`advance_chain`]): the steps that can now start are enqueued, or reused by run key;
//! - every `sweep_every`: runs whose worker stopped renewing its lease are taken back, and every
//!   open chain is advanced (an event lost while the connection was down is caught up here);
//! - every `refresh_every`: the watches follow the pipelines (added, changed, disabled).
//!
//! Several conductors may run: chains and one live run per step are unique in the database, so
//! the same work is never planned twice.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orch_core::artifacts::{ArtifactKind, RunKey};
use orch_core::{ChainState, RunState};
use orch_db::chains::ChainRun;
use orch_db::{Db, DbError, NewRun};
use orch_pipeline::{ChainOutcome, Output, StepStatus};
use orch_watch::Watcher;

use crate::{RunnerResult, ingest};

#[derive(Debug, Clone)]
pub struct ConductorConfig {
    pub scan_every: Duration,
    pub sweep_every: Duration,
    pub refresh_every: Duration,
}

impl Default for ConductorConfig {
    fn default() -> Self {
        Self {
            scan_every: Duration::from_secs(5),
            sweep_every: Duration::from_secs(30),
            refresh_every: Duration::from_secs(60),
        }
    }
}

/// A watched folder of one pipeline.
struct Watched {
    project: String,
    pipeline: String,
    kind: ArtifactKind,
    /// The watch as the spec gave it: a change starts the watcher over
    signature: String,
    watcher: Watcher,
}

pub struct Conductor {
    db: Db,
    config: ConductorConfig,
    /// By (project, pipeline)
    watched: BTreeMap<(String, String), Watched>,
}

impl Conductor {
    pub fn new(db: Db, config: ConductorConfig) -> Self {
        Self { db, config, watched: BTreeMap::new() }
    }

    /// Runs until the process ends (or the database cannot be reached at start).
    pub async fn run(mut self) -> RunnerResult<()> {
        let mut events = self.db.events().await?;
        let mut tick = tokio::time::interval(self.config.scan_every);
        let (mut swept, mut refreshed) = (None::<Instant>, None::<Instant>);
        loop {
            tokio::select! {
                event = events.next() => match event {
                    Ok(event) if event.state.is_terminal() => {
                        if let Some(chain) = event.chain {
                            log_err("advance chain", advance_chain(&self.db, chain).await);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!("run events: {e}");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                },
                _ = tick.tick() => {
                    let now = Instant::now();
                    if refreshed.is_none_or(|t| now.duration_since(t) >= self.config.refresh_every) {
                        log_err("refresh watches", self.refresh().await);
                        refreshed = Some(now);
                    }
                    self.scan().await;
                    if swept.is_none_or(|t| now.duration_since(t) >= self.config.sweep_every) {
                        log_err("sweep", self.sweep().await);
                        swept = Some(now);
                    }
                }
            }
        }
    }

    /// The watches of the enabled pipelines; a watch whose folder or pattern changed starts over.
    async fn refresh(&mut self) -> RunnerResult<()> {
        let mut next = BTreeMap::new();
        for row in self.db.pipelines(None, true).await? {
            let spec = match orch_pipeline::from_json(&row.spec) {
                Ok(spec) => spec,
                Err(e) => {
                    tracing::warn!(project = row.project, pipeline = row.name, "{e}");
                    continue;
                }
            };
            let Some(trigger) = spec.trigger else { continue };
            let Some(watch) = trigger.watch else { continue };
            let kind = match ArtifactKind::parse(&trigger.kind) {
                Ok(kind) => kind,
                Err(e) => {
                    tracing::warn!(project = row.project, pipeline = row.name, "{e}");
                    continue;
                }
            };
            let signature = format!("{kind} {watch:?}");
            let key = (row.project.clone(), row.name.clone());
            let stable = Duration::from_secs(watch.stable_secs);
            let watched = match self.watched.remove(&key) {
                Some(old) if old.signature == signature => old,
                _ => Watched {
                    project: row.project,
                    pipeline: row.name,
                    kind,
                    signature,
                    watcher: Watcher::new(&watch.folder, &watch.pattern, stable, watch.recursive),
                },
            };
            next.insert(key, watched);
        }
        self.watched = next;
        Ok(())
    }

    async fn scan(&mut self) {
        let now = Instant::now();
        for watched in self.watched.values_mut() {
            let found = match watched.watcher.scan(now) {
                Ok(found) => found,
                Err(e) => {
                    tracing::warn!(folder = %watched.watcher.folder().display(), "cannot scan: {e}");
                    continue;
                }
            };
            for entry in found {
                let ingested =
                    ingest::ingest(&self.db, &watched.project, &entry.path, &watched.kind, &watched.pipeline).await;
                match ingested {
                    Ok(artifact) => log_err(
                        "start chain",
                        ingest::start_chains(&self.db, &artifact, Some(&watched.pipeline)).await.map(|_| ()),
                    ),
                    Err(e) => tracing::warn!(path = %entry.path.display(), "not ingested: {e}"),
                }
            }
        }
    }

    async fn sweep(&self) -> RunnerResult<()> {
        for run in self.db.requeue_expired().await? {
            tracing::warn!(run = run.id, state = %run.state, "taken back from a silent worker");
        }
        for chain in self.db.open_chains().await? {
            log_err("advance chain", advance_chain(&self.db, chain.id).await);
        }
        Ok(())
    }
}

/// Plans what chain `chain` does next: enqueues the steps that can start (a step whose run key
/// matches a succeeded run is reused at once, and planning goes on from its outputs), and closes
/// the chain when it is done or failed.
pub async fn advance_chain(db: &Db, chain: i64) -> RunnerResult<()> {
    let record = db.chain(chain).await?;
    if record.state != ChainState::Open {
        return Ok(());
    }
    let pipeline = db.pipeline(&record.project, &record.pipeline).await?;
    let spec = orch_pipeline::from_json(&pipeline.spec)?;
    let trigger = db.artifact(&record.project, &record.trigger).await?;
    loop {
        let status = status(&db.chain_runs(chain).await?);
        let next = orch_pipeline::advance(&spec, (&trigger.id, &trigger.kind), &status)?;
        match next.outcome {
            ChainOutcome::Done | ChainOutcome::Failed => {
                if let Some(reason) = &next.reason {
                    tracing::warn!(chain, "chain failed: {reason}");
                }
                let state = if next.outcome == ChainOutcome::Done { ChainState::Done } else { ChainState::Failed };
                db.set_chain_state(chain, state).await?;
                tracing::info!(chain, state = %state, "chain closed");
                return Ok(());
            }
            ChainOutcome::Open => {}
        }
        let mut reused = false;
        for planned in next.ready {
            let tool = db.tool(&planned.tool).await?;
            let input_refs = planned
                .inputs
                .iter()
                .map(|i| orch_core::artifacts::ArtifactRef {
                    id: i.id.clone(),
                    kind: i.kind.clone(),
                    name: i.name.clone(),
                })
                .collect::<Vec<_>>();
            let run_key =
                RunKey::new(&tool.tool_ref(), &planned.operation, &planned.recipe, &input_refs, &planned.params);
            let new = NewRun {
                project: record.project.clone(),
                chain: Some(chain),
                step: Some(planned.step.clone()),
                tool: tool.name.clone(),
                tool_version: tool.version.clone(),
                operation: planned.operation,
                recipe: planned.recipe,
                params: planned.params,
                inputs: planned.inputs,
                run_key,
                max_attempts: planned.max_attempts,
            };
            match db.enqueue(&new).await {
                Ok(run) => {
                    tracing::info!(chain, step = planned.step, run = run.id, state = %run.state, "planned");
                    reused |= run.state == RunState::Reused;
                }
                // Another conductor planned it first
                Err(DbError::Exists { .. }) => {}
                Err(e) => return Err(e.into()),
            }
        }
        // A reused step is done already: what reads it can be planned now
        if !reused {
            return Ok(());
        }
    }
}

/// Each step's status, from its latest run.
fn status(runs: &[ChainRun]) -> BTreeMap<String, StepStatus> {
    let mut status = BTreeMap::new();
    for chain_run in runs {
        let Some(step) = &chain_run.run.step else { continue };
        let now = match chain_run.run.state {
            RunState::Queued | RunState::Running => StepStatus::Live,
            RunState::Succeeded | RunState::Reused => StepStatus::Done(
                chain_run
                    .outputs
                    .iter()
                    .map(|o| Output { port: o.port.clone(), id: o.id.clone(), kind: o.kind.clone() })
                    .collect(),
            ),
            RunState::Failed | RunState::Cancelled => StepStatus::Failed,
        };
        // Runs come oldest first: a retry stands for the step
        status.insert(step.clone(), now);
    }
    status
}

fn log_err<E: std::fmt::Display>(what: &str, result: Result<(), E>) {
    if let Err(e) = result {
        tracing::warn!("{what}: {e}");
    }
}
