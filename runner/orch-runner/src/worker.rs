//! The worker: takes runs from the queue and carries them out.
//!
//! For each claimed run: the tool is started headless (kitchen-tool `ToolClient`; kept running
//! for the next run of the same tool), its inputs resolved to paths (an external input that
//! changed since it was identified fails the run), its outputs written into the run's staging
//! folder. While the tool runs, the lease is renewed. Then each output is identified, committed to
//! the store, given its provenance record and sealed, and the run finished in one transaction.
//!
//! Failures: the tool process dying, or a store or database error on the way, is retried (the run
//! goes back to the queue after a pause, until its attempts run out). The tool refusing the run,
//! a changed input, or a tool version that is not the one planned fails it for good: another
//! attempt would do the same.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orch_core::artifacts::{ArtifactRef, Provenance, identify};
use orch_core::tool::{RunInput, RunReport, RunRequest, ToolClient};
use orch_core::{ArtifactRecord, Origin, RunRecord, ToolEntry, now_unix};
use orch_db::{Db, DbError};
use orch_store::Store;

use crate::RunnerResult;

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// How this worker signs its runs (`host-1`, `gpu-0`); unique among the workers.
    pub name: String,
    /// How long a claimed run stays this worker's without a heartbeat; renewed every third of it.
    pub lease: Duration,
    /// Only runs of these tools (none: any).
    pub tools: Option<Vec<String>>,
    /// How long to wait for a queued run before looking again, when no event arrives.
    pub poll: Duration,
}

impl WorkerConfig {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), lease: Duration::from_secs(120), tools: None, poll: Duration::from_secs(15) }
    }
}

/// Why an attempt failed, and whether another could succeed.
struct Failure {
    message: String,
    retryable: bool,
}

impl Failure {
    fn retry(message: impl std::fmt::Display) -> Self {
        Self { message: message.to_string(), retryable: true }
    }

    fn fatal(message: impl std::fmt::Display) -> Self {
        Self { message: message.to_string(), retryable: false }
    }
}

pub struct Worker {
    db: Db,
    store: Store,
    config: WorkerConfig,
    /// Started tools by name, kept for the next run.
    tools: Arc<Mutex<BTreeMap<String, ToolClient>>>,
}

impl Worker {
    pub fn new(db: Db, store: Store, config: WorkerConfig) -> Self {
        Self { db, store, config, tools: Arc::default() }
    }

    /// Runs until the process ends.
    pub async fn run(self) -> RunnerResult<()> {
        let mut events = self.db.events().await?;
        tracing::info!(worker = self.config.name, "waiting for runs");
        loop {
            match self.db.claim(&self.config.name, self.config.lease, self.config.tools.as_deref()).await {
                Ok(Some(run)) => {
                    self.carry_out(run).await;
                    continue;
                }
                Ok(None) => {}
                Err(e) => tracing::warn!("claim: {e}"),
            }
            // Until a run is queued, or the poll passes (a retry's pause, a lost notification)
            tokio::select! {
                _ = events.next() => {}
                _ = tokio::time::sleep(self.config.poll) => {}
            }
        }
    }

    /// One claimed run, start to end: finished, failed or given back.
    pub async fn carry_out(&self, run: RunRecord) {
        let id = run.id;
        tracing::info!(run = id, tool = run.tool, operation = run.operation, attempt = run.attempts, "running");
        let heartbeat = self.heartbeat(id);
        let staging = self.store.staging(id, run.attempts);
        let result = match &staging {
            Ok(staging) => self.attempt(&run, staging.clone()).await,
            Err(e) => Err(Failure::retry(e)),
        };
        heartbeat.abort();
        let ended = match result {
            Ok((outputs, report)) => self.db.finish(id, &self.config.name, &outputs, &report).await.map(|_| ()),
            Err(failure) => {
                tracing::warn!(run = id, retryable = failure.retryable, "{}", failure.message);
                self.db.fail(id, &self.config.name, &failure.message, failure.retryable).await.map(|_| ())
            }
        };
        match ended {
            Ok(()) => tracing::info!(run = id, "ended"),
            // Taken back or cancelled meanwhile: what was committed stays in the store (content
            // addressed, so harmless) and is recorded by whichever attempt finishes
            Err(DbError::LeaseLost(_)) => tracing::warn!(run = id, "no longer this worker's; its result is dropped"),
            Err(e) => tracing::warn!(run = id, "could not record the end: {e}"),
        }
        if let Ok(staging) = staging {
            if let Err(e) = self.store.discard(&staging) {
                tracing::warn!(run = id, "staging folder left behind: {e}");
            }
        }
    }

    /// Renews the lease every third of it until aborted.
    fn heartbeat(&self, run: i64) -> tokio::task::JoinHandle<()> {
        let (db, name, lease) = (self.db.clone(), self.config.name.clone(), self.config.lease);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(lease / 3).await;
                match db.heartbeat(run, &name, lease).await {
                    Ok(true) => {}
                    Ok(false) => {
                        tracing::warn!(run, "lease lost: the run was taken back or cancelled");
                        return;
                    }
                    Err(e) => tracing::warn!(run, "heartbeat: {e}"),
                }
            }
        })
    }

    async fn attempt(
        &self,
        run: &RunRecord,
        staging: PathBuf,
    ) -> Result<(Vec<(String, ArtifactRecord)>, RunReport), Failure> {
        let tool = self.db.tool(&run.tool).await.map_err(Failure::retry)?;
        if tool.version != run.tool_version {
            return Err(Failure::fatal(format!(
                "planned with {} {}, {} is registered now: plan it again",
                run.tool, run.tool_version, tool.version
            )));
        }
        let mut inputs = Vec::new();
        for input in &run.inputs {
            let artifact = self.db.artifact(&run.project, &input.id).await.map_err(Failure::retry)?;
            let path = self.store.path(&artifact.location).map_err(Failure::fatal)?;
            inputs.push(RunInput { name: input.name.clone(), kind: input.kind.clone(), path, id: input.id.clone() });
        }
        let request = RunRequest {
            operation: run.operation.clone(),
            recipe: run.recipe.clone(),
            inputs,
            output_dir: staging,
            params: run.params.clone(),
        };
        if request.run_key(&tool.tool_ref()) != run.run_key {
            return Err(Failure::fatal("the run's key does not match its fields"));
        }

        let started = now_unix();
        let report = self.run_tool(&tool, request.clone()).await?;
        let finished = now_unix();

        let mut outputs = Vec::new();
        for output in &report.outputs {
            let path = output.path.clone();
            let identity = tokio::task::spawn_blocking(move || identify(&path))
                .await
                .map_err(Failure::retry)?
                .map_err(Failure::retry)?;
            let committed = self.store.commit(&output.path, &identity.id).map_err(Failure::retry)?;
            if committed.new {
                let artifact =
                    ArtifactRef { id: identity.id.clone(), kind: output.kind.clone(), name: output.name.clone() };
                let mut provenance = Provenance::new(
                    artifact,
                    tool.tool_ref(),
                    &run.operation,
                    &run.recipe,
                    run.input_refs(),
                    run.params.clone(),
                    started as u64,
                    finished as u64,
                );
                provenance.host = Some(self.config.name.clone());
                provenance.write(&committed.path).map_err(Failure::retry)?;
                self.store.seal(&committed.path).map_err(Failure::retry)?;
            }
            let record = ArtifactRecord {
                project: run.project.clone(),
                id: identity.id,
                kind: output.kind.clone(),
                location: committed.location,
                bytes: identity.bytes,
                files: identity.files,
                origin: Origin::Produced { run: run.id, port: output.name.clone() },
                created_unix: finished,
            };
            outputs.push((output.name.clone(), record));
        }
        Ok((outputs, report))
    }

    /// Runs `request` on `tool` (started now, or kept from an earlier run), on a blocking thread.
    async fn run_tool(&self, tool: &ToolEntry, request: RunRequest) -> Result<RunReport, Failure> {
        let tools = self.tools.clone();
        let entry = tool.clone();
        let folder = request.output_dir.display().to_string();
        tokio::task::spawn_blocking(move || {
            let kept = tools.lock().unwrap_or_else(|e| e.into_inner()).remove(&entry.name);
            // A kept tool that died since is started again
            let kept = kept.and_then(|mut client| client.alive().then_some(client));
            let mut client = match kept {
                Some(client) => client,
                None => {
                    let client = ToolClient::start(&entry.command.program, &entry.command.args())
                        .map_err(|e| Failure::retry(format!("{} did not start: {e}", entry.name)))?;
                    if client.description().version != entry.version {
                        return Err(Failure::fatal(format!(
                            "{} answers as version {}, registered as {}: register it again (orch tool add)",
                            entry.name,
                            client.description().version,
                            entry.version
                        )));
                    }
                    client
                }
            };
            let result = client.run(&request, &mut |message, fraction| {
                tracing::debug!(folder, ?fraction, "{message}");
            });
            let alive = client.alive();
            if alive {
                tools.lock().unwrap_or_else(|e| e.into_inner()).insert(entry.name.clone(), client);
            }
            // The tool answered with an error: it would again. It died: another attempt may not.
            result.map_err(|e| if alive { Failure::fatal(e) } else { Failure::retry(e) })
        })
        .await
        .map_err(Failure::retry)?
    }
}
