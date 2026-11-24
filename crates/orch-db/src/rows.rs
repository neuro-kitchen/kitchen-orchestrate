//! Rows into the model's types. Each table's columns are selected by one constant, so a query
//! and its reader cannot drift apart; times come out as Unix seconds.

use orch_core::artifacts::{ArtifactId, ArtifactKind, RunKey};
use orch_core::{
    ArtifactRecord, ChainRecord, ChainState, Location, Origin, Project, ReviewFlagRecord, RunInputRef, RunRecord,
    RunState, ToolCommand, ToolEntry,
};
use serde::de::DeserializeOwned;
use sqlx::Row as _;
use sqlx::postgres::PgRow;
use sqlx::types::Json;

use crate::{DbError, DbResult};

pub const PROJECT: &str = "name, description, extract(epoch from created_at)::bigint AS created_unix";

pub const TOOL: &str =
    "name, version, command, image, description, extract(epoch from registered_at)::bigint AS registered_unix";

pub const ARTIFACT: &str =
    "project, id, kind, location, bytes, files, origin, extract(epoch from created_at)::bigint AS created_unix";

pub const CHAIN: &str = "id, project, pipeline, trigger, state, extract(epoch from created_at)::bigint AS created_unix, \
     extract(epoch from finished_at)::bigint AS finished_unix";

pub const RUN: &str = "id, project, chain, step, tool, tool_version, operation, recipe, params, inputs, run_key, state, \
     attempts, max_attempts, worker, error, reused_from, report, \
     extract(epoch from created_at)::bigint AS created_unix, \
     extract(epoch from started_at)::bigint AS started_unix, \
     extract(epoch from finished_at)::bigint AS finished_unix";

pub const REVIEW_FLAG: &str =
    "id, run, output, reason, resolved, extract(epoch from created_at)::bigint AS created_unix";

fn json<T: DeserializeOwned>(row: &PgRow, column: &str) -> DbResult<T> {
    Ok(row.try_get::<Json<T>, _>(column)?.0)
}

fn invalid(e: impl std::fmt::Display) -> DbError {
    DbError::Invalid(e.to_string())
}

pub fn artifact_id(text: &str) -> DbResult<ArtifactId> {
    ArtifactId::parse(text).map_err(invalid)
}

pub fn project(row: &PgRow) -> DbResult<Project> {
    Ok(Project {
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        created_unix: row.try_get("created_unix")?,
    })
}

pub fn tool(row: &PgRow) -> DbResult<ToolEntry> {
    Ok(ToolEntry {
        name: row.try_get("name")?,
        version: row.try_get("version")?,
        command: json::<ToolCommand>(row, "command")?,
        image: row.try_get("image")?,
        description: json(row, "description")?,
        registered_unix: row.try_get("registered_unix")?,
    })
}

pub fn artifact(row: &PgRow) -> DbResult<ArtifactRecord> {
    Ok(ArtifactRecord {
        project: row.try_get("project")?,
        id: artifact_id(row.try_get("id")?)?,
        kind: ArtifactKind::parse(row.try_get("kind")?).map_err(invalid)?,
        location: json::<Location>(row, "location")?,
        bytes: row.try_get::<i64, _>("bytes")? as u64,
        files: row.try_get::<i64, _>("files")? as u64,
        origin: json::<Origin>(row, "origin")?,
        created_unix: row.try_get("created_unix")?,
    })
}

pub fn chain(row: &PgRow) -> DbResult<ChainRecord> {
    Ok(ChainRecord {
        id: row.try_get("id")?,
        project: row.try_get("project")?,
        pipeline: row.try_get("pipeline")?,
        trigger: artifact_id(row.try_get("trigger")?)?,
        state: ChainState::parse(row.try_get("state")?)?,
        created_unix: row.try_get("created_unix")?,
        finished_unix: row.try_get("finished_unix")?,
    })
}

pub fn run(row: &PgRow) -> DbResult<RunRecord> {
    Ok(RunRecord {
        id: row.try_get("id")?,
        project: row.try_get("project")?,
        chain: row.try_get("chain")?,
        step: row.try_get("step")?,
        tool: row.try_get("tool")?,
        tool_version: row.try_get("tool_version")?,
        operation: row.try_get("operation")?,
        recipe: json(row, "recipe")?,
        params: json(row, "params")?,
        inputs: json::<Vec<RunInputRef>>(row, "inputs")?,
        run_key: RunKey::parse(row.try_get("run_key")?).map_err(invalid)?,
        state: RunState::parse(row.try_get("state")?)?,
        attempts: row.try_get("attempts")?,
        max_attempts: row.try_get("max_attempts")?,
        worker: row.try_get("worker")?,
        error: row.try_get("error")?,
        reused_from: row.try_get("reused_from")?,
        report: row.try_get::<Option<Json<_>>, _>("report")?.map(|j| j.0),
        created_unix: row.try_get("created_unix")?,
        started_unix: row.try_get("started_unix")?,
        finished_unix: row.try_get("finished_unix")?,
    })
}

pub fn review_flag(row: &PgRow) -> DbResult<ReviewFlagRecord> {
    Ok(ReviewFlagRecord {
        id: row.try_get("id")?,
        run: row.try_get("run")?,
        output: row.try_get("output")?,
        reason: row.try_get("reason")?,
        resolved: row.try_get("resolved")?,
        created_unix: row.try_get("created_unix")?,
    })
}
