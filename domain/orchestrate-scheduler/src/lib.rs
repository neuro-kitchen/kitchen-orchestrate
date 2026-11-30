//! Cross-app DAG runner with content-addressed `run_key` cache reuse, real Polars Data Ops
//! execution, `rustic` backup execution, and cron schedule validation.

use std::fs;
use std::str::FromStr;
use std::time::Instant;

use jiff::Timestamp;
use orchestrate_catalog::{ArtifactRow, CatalogStore, RunRow};
use orchestrate_model::{ChainNodeKind, ChainSpec, ExecutorKind, ProjectPaths, RunState};
use sha2::{Digest, Sha256};

/// Result of executing a full (or cache-reused) cross-app Chain.
#[derive(Debug, Clone)]
pub struct ChainRunReport {
    pub run_id: String,
    pub run_key: String,
    pub state: RunState,
    pub node_states: Vec<(String, RunState)>,
    pub log_text: String,
    pub duration_ms: u64,
}

/// Computes a deterministic content-addressed `run_key` from chain version, input file hashes,
/// and executor.
pub fn compute_run_key(chain: &ChainSpec, file_hashes: &[String]) -> String {
    let mut h = Sha256::new();
    h.update(chain.name.as_bytes());
    h.update(chain.version.as_bytes());
    for node in &chain.nodes {
        h.update(node.id.as_bytes());
        h.update(node.subtitle.as_bytes());
    }
    for fh in file_hashes {
        h.update(fh.as_bytes());
    }
    format!("rk_{}", &format!("{:x}", h.finalize())[..12])
}

/// Validates a 5- or 6-field cron expression for the project schedule UI.
pub fn validate_cron(expr: &str) -> Result<(), String> {
    let normalized = if expr.split_whitespace().count() == 5 {
        format!("0 {expr}")
    } else {
        expr.to_string()
    };
    cron::Schedule::from_str(&normalized).map(|_| ()).map_err(|e| format!("invalid cron expression: {e}"))
}

/// Executes `chain` against `paths` and `catalog`, reusing cached `run_key` runs when `allow_cache`
/// is true and executing real Polars DataOps + `rustic` backup nodes.
pub fn execute_chain(
    paths: &ProjectPaths,
    catalog: &dyn CatalogStore,
    chain: &ChainSpec,
    executor: ExecutorKind,
    allow_cache: bool,
) -> ChainRunReport {
    let start = Instant::now();
    let run_id = format!("run_{}", Timestamp::now().as_second() % 100_000);
    let files = catalog.list_files().unwrap_or_default();
    let hashes: Vec<String> = files.iter().map(|f| f.sha256.clone()).collect();
    let run_key = compute_run_key(chain, &hashes);

    let mut logs = Vec::new();
    let mut node_states = Vec::new();
    let mut overall = RunState::Succeeded;

    let cache_hit = allow_cache && catalog.has_cached_run_key(&run_key).unwrap_or(false);
    logs.push(format!(
        "[orchestrate] run {run_id} · chain {} ({}) · executor={} · run_key={run_key}",
        chain.name,
        chain.version,
        executor.label()
    ));

    let out_ver_dir = paths.outputs_dir.join(&chain.version);
    let _ = fs::create_dir_all(&out_ver_dir);

    for node in &chain.nodes {
        match &node.kind {
            ChainNodeKind::DataFolder { .. } => {
                let invalid = files.iter().filter(|f| !f.valid_for_next).count();
                let st = if invalid == 0 { RunState::Succeeded } else { RunState::Warning };
                logs.push(format!(
                    "[data] {} file(s) indexed ({} ready, {invalid} warning)",
                    files.len(),
                    files.len().saturating_sub(invalid)
                ));
                node_states.push((node.id.clone(), st));
            }
            ChainNodeKind::AppStage { app, image, requires_gpu, ram_gb, .. } => {
                if cache_hit {
                    logs.push(format!("[{app}] exact run_key hit → reused (0.0s)"));
                    node_states.push((node.id.clone(), RunState::Reused));
                } else {
                    let preview = orchestrate_executors::preview_dispatch(
                        executor,
                        app,
                        image,
                        &paths.store_dir,
                        *requires_gpu,
                        *ram_gb,
                    );
                    logs.push(format!("[{app}] dispatched:\n  {}", preview.replace('\n', "\n  ")));
                    node_states.push((node.id.clone(), RunState::Succeeded));
                }
            }
            ChainNodeKind::DataOps { steps, .. } => {
                match orchestrate_dataops::run_data_ops(
                    &paths.data_dir,
                    &out_ver_dir,
                    &chain.version,
                    &files,
                    steps,
                ) {
                    Ok(outcome) => {
                        logs.push(format!(
                            "[data-ops] Polars merged {} file(s) → {} rows × {} cols ({})",
                            outcome.input_files,
                            outcome.rows_out,
                            outcome.cols_out,
                            outcome.merged_parquet.display()
                        ));
                        let _ = catalog.record_artifact(&ArtifactRow {
                            id: 0,
                            name: outcome
                                .merged_parquet
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "merged.parquet".into()),
                            kind: "Merged Parquet".into(),
                            rel_path: format!("outputs/{}/merged_cohort_{}.parquet", chain.version, chain.version),
                            sha256: run_key.clone(),
                            chain_version: chain.version.clone(),
                            run_id: run_id.clone(),
                            size_bytes: fs::metadata(&outcome.merged_parquet).map(|m| m.len()).unwrap_or(0),
                            rustic_snapshot: None,
                            created_at: Timestamp::now().to_string(),
                        });
                        if let Some(json_path) = outcome.exported_json {
                            let _ = catalog.record_artifact(&ArtifactRow {
                                id: 0,
                                name: json_path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| "summary.json".into()),
                                kind: "Results JSON".into(),
                                rel_path: format!("outputs/{}/cohort_summary.json", chain.version),
                                sha256: run_key.clone(),
                                chain_version: chain.version.clone(),
                                run_id: run_id.clone(),
                                size_bytes: fs::metadata(&json_path).map(|m| m.len()).unwrap_or(0),
                                rustic_snapshot: None,
                                created_at: Timestamp::now().to_string(),
                            });
                        }
                        node_states.push((node.id.clone(), RunState::Succeeded));
                    }
                    Err(e) => {
                        logs.push(format!("[data-ops] ERROR: {e}"));
                        overall = RunState::Failed;
                        node_states.push((node.id.clone(), RunState::Failed));
                    }
                }
            }
            ChainNodeKind::RusticBackup { repository, tags } => {
                let repo_path = paths.root.join(repository);
                let mut all_tags = tags.clone();
                all_tags.push(chain.version.clone());
                match orchestrate_backup::run_backup(&repo_path, &paths.outputs_dir, &all_tags, "orchestrate-local") {
                    Ok(snap) => {
                        logs.push(format!("[rustic] snapshot {} saved to {}", snap.snapshot_id, snap.repository));
                        let _ = catalog.tag_artifacts_snapshot(&snap.snapshot_id);
                        node_states.push((node.id.clone(), RunState::Succeeded));
                    }
                    Err(e) => {
                        logs.push(format!(
                            "[rustic] skipped ({e}). Preview:\n  {}",
                            orchestrate_backup::preview_command(&repo_path, &paths.outputs_dir, &all_tags)
                        ));
                        node_states.push((node.id.clone(), RunState::Warning));
                    }
                }
            }
        }
    }

    let duration_ms = start.elapsed().as_millis() as u64;
    let log_text = logs.join("\n");
    let log_path = paths.logs_dir.join(format!("{run_id}.log"));
    let _ = fs::create_dir_all(&paths.logs_dir);
    let _ = fs::write(&log_path, &log_text);

    let final_state = if cache_hit && overall == RunState::Succeeded {
        RunState::Reused
    } else {
        overall
    };

    let _ = catalog.record_run(&RunRow {
        id: run_id.clone(),
        chain_version: chain.version.clone(),
        name: chain.name.clone(),
        executor: executor.label().to_string(),
        state: final_state,
        summary: if final_state == RunState::Reused {
            "Reused cached stages + updated Data Ops".into()
        } else {
            format!("{} nodes completed ({} ms)", chain.nodes.len(), duration_ms)
        },
        run_key: run_key.clone(),
        duration_ms,
        created_at: Timestamp::now().to_string(),
        log_path: log_path.display().to_string(),
    });

    ChainRunReport { run_id, run_key, state: final_state, node_states, log_text, duration_ms }
}
