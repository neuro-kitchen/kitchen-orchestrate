//! Projects, registered tools and pipelines.

use orch_core::{Project, ToolEntry, check_name};
use sqlx::Row as _;
use sqlx::types::Json;

use crate::error::is_unique_violation;
use crate::{Db, DbError, DbResult, rows};

/// A pipeline as stored: its spec is orch-pipeline's `PipelineSpec` as JSON (this crate sits
/// below the pipeline crate and keeps it as data).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PipelineRow {
    pub project: String,
    pub name: String,
    pub spec: serde_json::Value,
    pub enabled: bool,
}

impl Db {
    pub async fn create_project(&self, name: &str, description: &str) -> DbResult<Project> {
        check_name("project", name)?;
        let sql = format!("INSERT INTO projects (name, description) VALUES ($1, $2) RETURNING {}", rows::PROJECT);
        match sqlx::query(&sql).bind(name).bind(description).fetch_one(self.pool()).await {
            Ok(row) => rows::project(&row),
            Err(e) if is_unique_violation(&e) => Err(DbError::Exists { what: "project", key: name.to_string() }),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn project(&self, name: &str) -> DbResult<Project> {
        let sql = format!("SELECT {} FROM projects WHERE name = $1", rows::PROJECT);
        let row = sqlx::query(&sql).bind(name).fetch_optional(self.pool()).await?;
        row.map_or_else(|| Err(DbError::NotFound { what: "project", key: name.to_string() }), |r| rows::project(&r))
    }

    pub async fn projects(&self) -> DbResult<Vec<Project>> {
        let sql = format!("SELECT {} FROM projects ORDER BY name", rows::PROJECT);
        sqlx::query(&sql).fetch_all(self.pool()).await?.iter().map(rows::project).collect()
    }

    /// Registers a tool, or replaces the version registered under its name.
    pub async fn put_tool(&self, tool: &ToolEntry) -> DbResult<()> {
        check_name("tool", &tool.name)?;
        sqlx::query(
            "INSERT INTO tools (name, version, command, image, description) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (name) DO UPDATE SET version = $2, command = $3, image = $4, description = $5,
                 registered_at = now()",
        )
        .bind(&tool.name)
        .bind(&tool.version)
        .bind(Json(&tool.command))
        .bind(&tool.image)
        .bind(Json(&tool.description))
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn tool(&self, name: &str) -> DbResult<ToolEntry> {
        let sql = format!("SELECT {} FROM tools WHERE name = $1", rows::TOOL);
        let row = sqlx::query(&sql).bind(name).fetch_optional(self.pool()).await?;
        row.map_or_else(|| Err(DbError::NotFound { what: "tool", key: name.to_string() }), |r| rows::tool(&r))
    }

    pub async fn tools(&self) -> DbResult<Vec<ToolEntry>> {
        let sql = format!("SELECT {} FROM tools ORDER BY name", rows::TOOL);
        sqlx::query(&sql).fetch_all(self.pool()).await?.iter().map(rows::tool).collect()
    }

    /// Adds a pipeline to a project, or replaces its spec (chains already started keep the runs
    /// they made; the steps still to plan follow the new spec).
    pub async fn put_pipeline(
        &self,
        project: &str,
        name: &str,
        spec: &serde_json::Value,
        enabled: bool,
    ) -> DbResult<()> {
        check_name("pipeline", name)?;
        self.project(project).await?;
        sqlx::query(
            "INSERT INTO pipelines (project, name, spec, enabled) VALUES ($1, $2, $3, $4)
             ON CONFLICT (project, name) DO UPDATE SET spec = $3, enabled = $4, updated_at = now()",
        )
        .bind(project)
        .bind(name)
        .bind(Json(spec))
        .bind(enabled)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn set_pipeline_enabled(&self, project: &str, name: &str, enabled: bool) -> DbResult<()> {
        let done =
            sqlx::query("UPDATE pipelines SET enabled = $3, updated_at = now() WHERE project = $1 AND name = $2")
                .bind(project)
                .bind(name)
                .bind(enabled)
                .execute(self.pool())
                .await?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound { what: "pipeline", key: format!("{project}/{name}") });
        }
        Ok(())
    }

    pub async fn pipeline(&self, project: &str, name: &str) -> DbResult<PipelineRow> {
        let row = sqlx::query("SELECT project, name, spec, enabled FROM pipelines WHERE project = $1 AND name = $2")
            .bind(project)
            .bind(name)
            .fetch_optional(self.pool())
            .await?
            .ok_or_else(|| DbError::NotFound { what: "pipeline", key: format!("{project}/{name}") })?;
        pipeline_row(&row)
    }

    /// Pipelines of one project, or of all; only the enabled ones when `enabled_only`.
    pub async fn pipelines(&self, project: Option<&str>, enabled_only: bool) -> DbResult<Vec<PipelineRow>> {
        let rows = sqlx::query(
            "SELECT project, name, spec, enabled FROM pipelines
             WHERE ($1::text IS NULL OR project = $1) AND (enabled OR NOT $2)
             ORDER BY project, name",
        )
        .bind(project)
        .bind(enabled_only)
        .fetch_all(self.pool())
        .await?;
        rows.iter().map(pipeline_row).collect()
    }
}

fn pipeline_row(row: &sqlx::postgres::PgRow) -> DbResult<PipelineRow> {
    Ok(PipelineRow {
        project: row.try_get("project")?,
        name: row.try_get("name")?,
        spec: row.try_get::<Json<serde_json::Value>, _>("spec")?.0,
        enabled: row.try_get("enabled")?,
    })
}
