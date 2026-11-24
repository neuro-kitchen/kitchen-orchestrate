//! Artifact records.

use std::path::Path;

use orch_core::ArtifactRecord;
use orch_core::artifacts::ArtifactId;
use sqlx::types::Json;

use crate::{Db, DbError, DbResult, rows};

impl Db {
    /// Records an artifact; false when the project already had these bytes (the record kept is
    /// the first one: its origin says where they first came from).
    pub async fn add_artifact(&self, record: &ArtifactRecord) -> DbResult<bool> {
        let done = insert(record).execute(self.pool()).await?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn artifact(&self, project: &str, id: &ArtifactId) -> DbResult<ArtifactRecord> {
        let sql = format!("SELECT {} FROM artifacts WHERE project = $1 AND id = $2", rows::ARTIFACT);
        let row = sqlx::query(&sql).bind(project).bind(id.as_str()).fetch_optional(self.pool()).await?;
        row.map_or_else(
            || Err(DbError::NotFound { what: "artifact", key: format!("{project}/{id}") }),
            |r| rows::artifact(&r),
        )
    }

    /// A project's artifacts, newest first; of one kind when `kind` is given.
    pub async fn artifacts(&self, project: &str, kind: Option<&str>, limit: i64) -> DbResult<Vec<ArtifactRecord>> {
        let sql = format!(
            "SELECT {} FROM artifacts WHERE project = $1 AND ($2::text IS NULL OR kind = $2)
             ORDER BY created_at DESC LIMIT $3",
            rows::ARTIFACT
        );
        let found = sqlx::query(&sql).bind(project).bind(kind).bind(limit).fetch_all(self.pool()).await?;
        found.iter().map(rows::artifact).collect()
    }

    /// The external artifact recorded at `path` with this size and modification time: the
    /// watcher's question before it hashes a file it found.
    pub async fn find_external(
        &self,
        project: &str,
        path: &Path,
        bytes: u64,
        mtime_unix: i64,
    ) -> DbResult<Option<ArtifactRecord>> {
        let path = path.to_str().ok_or_else(|| DbError::Invalid(format!("{}: not UTF-8", path.display())))?;
        let sql = format!(
            "SELECT {} FROM artifacts
             WHERE project = $1 AND location ->> 'at' = 'external' AND location ->> 'path' = $2
               AND (location ->> 'bytes')::bigint = $3 AND (location ->> 'mtime_unix')::bigint = $4
             LIMIT 1",
            rows::ARTIFACT
        );
        let row = sqlx::query(&sql)
            .bind(project)
            .bind(path)
            .bind(bytes as i64)
            .bind(mtime_unix)
            .fetch_optional(self.pool())
            .await?;
        row.map(|r| rows::artifact(&r)).transpose()
    }
}

/// The insert of one record, run on the pool or inside a transaction.
pub(crate) fn insert(record: &ArtifactRecord) -> sqlx::query::Query<'_, sqlx::Postgres, sqlx::postgres::PgArguments> {
    sqlx::query(
        "INSERT INTO artifacts (project, id, kind, location, bytes, files, origin) VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (project, id) DO NOTHING",
    )
    .bind(&record.project)
    .bind(record.id.as_str())
    .bind(record.kind.as_str())
    .bind(Json(&record.location))
    .bind(record.bytes as i64)
    .bind(record.files as i64)
    .bind(Json(&record.origin))
}
