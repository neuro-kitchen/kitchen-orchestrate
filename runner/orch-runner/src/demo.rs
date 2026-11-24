//! A tool to try orch with, before lucem or dspk serve headless: `orch demo-tool` answers the
//! tool protocol (kitchen-tool) with two operations that chain.
//!
//! | Operation | Reads | Writes |
//! |---|---|---|
//! | `fingerprint` | `data`: any raw, Zarr, table or file artifact | `summary`: `table/csv` (name, bytes, files, id) |
//! | `note` | `summary`: `table/csv` | `report`: `file/markdown` |
//!
//! Recipes: `fingerprint` takes `{"label": "<text>"}` (optional), `note` takes
//! `{"title": "<text>"}` (optional). `fingerprint` flags an empty input for review.

use orch_core::artifacts::{ArtifactKind, KindPattern, identify};
use orch_core::tool::{
    HeadlessTool, InputPort, Operation, OutputPort, ReviewFlag, RunOutput, RunReport, RunRequest, ToolDescription,
};
use serde_json::{Value, json};

pub struct DemoTool;

fn kind(text: &str) -> ArtifactKind {
    ArtifactKind::parse(text).expect("a valid kind")
}

fn pattern(text: &str) -> KindPattern {
    KindPattern::parse(text).expect("a valid pattern")
}

/// A recipe's optional text field, or why it is not text.
fn text_field<'a>(recipe: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    match recipe.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(other) => Err(format!("{name}: expected text, got {other}")),
    }
}

impl HeadlessTool for DemoTool {
    fn description(&self) -> ToolDescription {
        let fingerprint = Operation {
            name: "fingerprint".into(),
            summary: "The size and content id of an artifact, as a one-row CSV table".into(),
            inputs: vec![InputPort {
                name: "data".into(),
                accepts: ["raw/*", "zarr/*", "table/*", "file/*"].map(pattern).into(),
                many: false,
                optional: false,
            }],
            outputs: vec![OutputPort { name: "summary".into(), kind: kind("table/csv") }],
            recipe_schema: json!({"type": "object", "properties": {"label": {"type": "string"}}}),
            resources: Default::default(),
        };
        let note = Operation {
            name: "note".into(),
            summary: "A Markdown note of a fingerprint table".into(),
            inputs: vec![InputPort {
                name: "summary".into(),
                accepts: vec![pattern("table/csv")],
                many: false,
                optional: false,
            }],
            outputs: vec![OutputPort { name: "report".into(), kind: kind("file/markdown") }],
            recipe_schema: json!({"type": "object", "properties": {"title": {"type": "string"}}}),
            resources: Default::default(),
        };
        ToolDescription {
            name: "orch-demo".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            tool_protocol: orch_core::tool::TOOL_PROTOCOL,
            operations: vec![fingerprint, note],
        }
    }

    fn validate(&self, operation: &Operation, recipe: &Value) -> Vec<String> {
        let field = if operation.name == "fingerprint" { "label" } else { "title" };
        let mut problems = Vec::new();
        if !recipe.is_object() && !recipe.is_null() {
            problems.push("the recipe is an object".to_string());
        } else if let Err(e) = text_field(recipe, field) {
            problems.push(e);
        }
        problems
    }

    fn run(&self, request: &RunRequest, progress: &mut dyn FnMut(&str, Option<f32>)) -> Result<RunReport, String> {
        let input = request.inputs.first().ok_or("one input")?;
        match request.operation.as_str() {
            "fingerprint" => {
                progress("hashing", None);
                let identity = identify(&input.path).map_err(|e| e.to_string())?;
                let name = input.path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                let label = text_field(&request.recipe, "label")?.unwrap_or(name);
                let path = request.output_dir.join("fingerprint.csv");
                let csv = format!(
                    "name,bytes,files,id\n{},{},{},{}\n",
                    label.replace([',', '\n'], " "),
                    identity.bytes,
                    identity.files,
                    identity.id
                );
                std::fs::write(&path, csv).map_err(|e| format!("{}: {e}", path.display()))?;
                let review = if identity.bytes == 0 {
                    vec![ReviewFlag { reason: format!("{name} is empty"), output: Some("summary".into()) }]
                } else {
                    Vec::new()
                };
                Ok(RunReport {
                    outputs: vec![RunOutput { name: "summary".into(), kind: kind("table/csv"), path }],
                    review,
                    summary: json!({"bytes": identity.bytes, "files": identity.files}),
                })
            }
            "note" => {
                let table =
                    std::fs::read_to_string(&input.path).map_err(|e| format!("{}: {e}", input.path.display()))?;
                let title = text_field(&request.recipe, "title")?.unwrap_or("Fingerprint");
                let mut note = format!("# {title}\n\n");
                for (i, line) in table.lines().enumerate() {
                    note.push_str(&format!("| {} |\n", line.replace(',', " | ")));
                    if i == 0 {
                        note.push_str(&format!("|{}\n", "---|".repeat(line.split(',').count())));
                    }
                }
                let path = request.output_dir.join("note.md");
                std::fs::write(&path, note).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok(RunReport {
                    outputs: vec![RunOutput { name: "report".into(), kind: kind("file/markdown"), path }],
                    review: Vec::new(),
                    summary: Value::Null,
                })
            }
            other => Err(format!("no operation {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use orch_core::tool::RunInput;

    use super::*;

    #[test]
    fn describes_two_operations_that_chain() {
        let description = DemoTool.description();
        description.check().unwrap();
        let fingerprint = description.operation("fingerprint").unwrap();
        let note = description.operation("note").unwrap();
        assert!(note.inputs[0].accepts.iter().any(|p| p.matches(&fingerprint.outputs[0].kind)));
        assert!(DemoTool.validate(fingerprint, &json!({"label": 3})).len() == 1);
        assert!(DemoTool.validate(note, &json!({"title": "Run 3"})).is_empty());
    }

    #[test]
    fn fingerprints_then_notes() {
        let dir = std::env::temp_dir().join(format!("orch-demo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out1")).unwrap();
        std::fs::create_dir_all(dir.join("out2")).unwrap();
        let data = dir.join("rec.bin");
        std::fs::write(&data, b"0123456789").unwrap();
        let id = identify(&data).unwrap().id;
        let run = |operation: &str, input: RunInput, out: &str| {
            let request = RunRequest {
                operation: operation.into(),
                recipe: json!({}),
                inputs: vec![input],
                output_dir: dir.join(out),
                params: json!({}),
            };
            DemoTool.run(&request, &mut |_, _| {}).unwrap()
        };
        let first = run("fingerprint", RunInput { name: "data".into(), kind: kind("raw/bin"), path: data, id }, "out1");
        let csv = std::fs::read_to_string(&first.outputs[0].path).unwrap();
        assert!(csv.starts_with("name,bytes,files,id\nrec.bin,10,1,sha256:"));
        let summary_id = identify(&first.outputs[0].path).unwrap().id;
        let input = RunInput {
            name: "summary".into(),
            kind: kind("table/csv"),
            path: first.outputs[0].path.clone(),
            id: summary_id,
        };
        let second = run("note", input, "out2");
        let note = std::fs::read_to_string(&second.outputs[0].path).unwrap();
        assert!(
            note.starts_with("# Fingerprint\n\n| name | bytes | files | id |\n|---|---|---|---|\n| rec.bin | 10 |")
        );
    }
}
