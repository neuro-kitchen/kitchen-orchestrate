//! Data arriving: a file or store found by a watch (or named by hand) becomes an artifact of the
//! project, and starts the pipelines whose trigger takes its kind.

use std::path::Path;

use orch_core::artifacts::{ArtifactKind, identify};
use orch_core::{ArtifactRecord, ChainRecord, Location, Origin, now_unix};
use orch_db::Db;
use orch_store::size_and_mtime;

use crate::{RunnerError, RunnerResult, advance_chain};

/// Records the file or store at `path` as an artifact of `project` of `kind`, where it is (not
/// copied). Already known with this size and modification time: the record is returned without
/// hashing. `source` says how it came (a pipeline's name for a watch, `manual` by hand).
pub async fn ingest(
    db: &Db,
    project: &str,
    path: &Path,
    kind: &ArtifactKind,
    source: &str,
) -> RunnerResult<ArtifactRecord> {
    let path = path.canonicalize().map_err(|e| RunnerError::Tool(format!("{}: {e}", path.display())))?;
    let (bytes, mtime_unix) = size_and_mtime(&path)?;
    if let Some(known) = db.find_external(project, &path, bytes, mtime_unix).await? {
        return Ok(known);
    }
    let hashed = path.clone();
    let identity = tokio::task::spawn_blocking(move || identify(&hashed)).await??;
    // Changed while it was hashed: the next scan sees it again
    if size_and_mtime(&path)? != (bytes, mtime_unix) {
        return Err(RunnerError::Tool(format!("{}: changed while it was identified", path.display())));
    }
    let record = ArtifactRecord {
        project: project.to_string(),
        id: identity.id,
        kind: kind.clone(),
        location: Location::External { path, bytes, mtime_unix },
        bytes: identity.bytes,
        files: identity.files,
        origin: Origin::Ingested { source: source.to_string() },
        created_unix: now_unix(),
    };
    if db.add_artifact(&record).await? {
        tracing::info!(project, id = %record.id, kind = %record.kind, "ingested");
        Ok(record)
    } else {
        // The same bytes were known from elsewhere: that record stands
        Ok(db.artifact(project, &record.id).await?)
    }
}

/// Starts every enabled pipeline of `project` whose trigger takes `artifact`'s kind (only
/// `pipeline` when given), and plans their first runs. Returns the chains started; a pipeline
/// this artifact already started is left alone.
pub async fn start_chains(
    db: &Db,
    artifact: &ArtifactRecord,
    pipeline: Option<&str>,
) -> RunnerResult<Vec<ChainRecord>> {
    let mut started = Vec::new();
    for row in db.pipelines(Some(&artifact.project), true).await? {
        if pipeline.is_some_and(|name| name != row.name) {
            continue;
        }
        let spec = orch_pipeline::from_json(&row.spec)?;
        let Some(trigger) = &spec.trigger else { continue };
        if ArtifactKind::parse(&trigger.kind)? != artifact.kind {
            continue;
        }
        if let Some(chain) = db.open_chain(&artifact.project, &row.name, &artifact.id).await? {
            tracing::info!(chain = chain.id, pipeline = row.name, trigger = %artifact.id, "chain started");
            advance_chain(db, chain.id).await?;
            started.push(chain);
        }
    }
    Ok(started)
}
