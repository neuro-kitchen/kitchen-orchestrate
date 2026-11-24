//! The pipeline spec: what a pipeline file holds (TOML or JSON). A trigger (the kind of artifact
//! that starts a chain, and optionally a folder to watch for it) and steps, each one operation of
//! one registered tool, its input ports wired to the trigger or to earlier steps' output ports.
//!
//! ```toml
//! schema_version = 1
//!
//! [trigger]
//! kind = "raw/spikeglx"
//! watch = { folder = "/data/incoming", pattern = "*.ap.bin", stable_secs = 60 }
//!
//! [[steps]]
//! id = "convert"
//! tool = "neuro-convert"
//! operation = "convert"
//! inputs = { recording = "trigger" }
//!
//! [[steps]]
//! id = "sort"
//! tool = "dspk"
//! operation = "sort"
//! inputs = { recording = "convert.nwb" }
//! recipe = { sorter = "threshold", threshold = 5.0 }
//! ```
//!
//! orch checks the wiring against the tools' descriptions ([`crate::validate`]): every source's
//! kind is one its port accepts. It never knows what the kinds mean.
//!
//! Change the format only together with [`SCHEMA_VERSION`] and a migration step (the session
//! document's `migrate.rs` holds the pattern); `docs/public/schemas/pipeline.schema.json` is
//! generated from these types and checked by a test.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{PipelineError, PipelineResult};

/// The version of the spec format this code writes and reads.
pub const SCHEMA_VERSION: u32 = 1;

/// The source naming the artifact that started the chain.
pub const TRIGGER: &str = "trigger";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PipelineSpec {
    pub schema_version: u32,
    /// What starts a chain; a pipeline without one is started by hand on an artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<Trigger>,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Trigger {
    /// The kind of artifact that starts a chain (`family/format`, kitchen-artifacts).
    pub kind: String,
    /// A folder to watch for such artifacts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<Watch>,
}

/// A folder orch watches (`orch conduct`). A file or store (a folder such as `*.zarr`) is taken
/// once it matches `pattern` and has not changed for `stable_secs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Watch {
    pub folder: PathBuf,
    /// A file name pattern: `*` any characters, `?` one.
    #[serde(default = "any")]
    pub pattern: String,
    /// Seconds without a change in size or modification time before a file is taken: an
    /// instrument still writing it is waited for.
    #[serde(default = "stable_secs")]
    pub stable_secs: u64,
    /// Also look in sub-folders.
    #[serde(default)]
    pub recursive: bool,
}

fn any() -> String {
    "*".into()
}

fn stable_secs() -> u64 {
    30
}

/// One operation of one tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Step {
    /// Unique in the pipeline; later steps read its outputs as `<id>.<port>`.
    pub id: String,
    /// A registered tool's name (`orch tool add`).
    pub tool: String,
    /// One of the tool's operations.
    pub operation: String,
    /// Each input port of the operation, and where it reads from: [`TRIGGER`] or
    /// `<step>.<output port>`; a list for a port that takes many.
    #[serde(default)]
    pub inputs: BTreeMap<String, Sources>,
    /// The operation's recipe: what it computes, validated by the tool.
    #[serde(default = "empty_object")]
    pub recipe: serde_json::Value,
    /// Run settings that do not change the result's meaning but are part of its run key.
    #[serde(default = "empty_object")]
    pub params: serde_json::Value,
    /// Attempts before a run of this step fails for good.
    #[serde(default = "max_attempts")]
    pub max_attempts: i32,
}

fn empty_object() -> serde_json::Value {
    serde_json::Value::Object(Default::default())
}

fn max_attempts() -> i32 {
    3
}

/// One source or several.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Sources {
    One(String),
    Many(Vec<String>),
}

impl Sources {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        let items: &[String] = match self {
            Self::One(one) => std::slice::from_ref(one),
            Self::Many(many) => many,
        };
        items.iter().map(String::as_str)
    }
}

/// A parsed source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    Trigger,
    Output { step: &'a str, port: &'a str },
}

impl<'a> Source<'a> {
    pub fn parse(step: &str, text: &'a str) -> PipelineResult<Self> {
        if text == TRIGGER {
            return Ok(Self::Trigger);
        }
        match text.split_once('.') {
            Some((from, port)) if !from.is_empty() && !port.is_empty() => Ok(Self::Output { step: from, port }),
            _ => Err(PipelineError::BadSource { step: step.to_string(), source: text.to_string() }),
        }
    }
}

impl Default for PipelineSpec {
    fn default() -> Self {
        Self { schema_version: SCHEMA_VERSION, trigger: None, steps: Vec::new() }
    }
}

impl PipelineSpec {
    pub fn step(&self, id: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.id == id)
    }

    /// The steps in an order where every step comes after the steps it reads, or why there is
    /// none: a newer format, a duplicate id, a source that is not a step, a cycle.
    pub fn order(&self) -> PipelineResult<Vec<&Step>> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(PipelineError::TooNew { found: self.schema_version, supported: SCHEMA_VERSION });
        }
        let mut ids = BTreeSet::new();
        for step in &self.steps {
            if !ids.insert(step.id.as_str()) || step.id == TRIGGER {
                return Err(PipelineError::DuplicateStep(step.id.clone()));
            }
        }
        let mut reads: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for step in &self.steps {
            let entry = reads.entry(&step.id).or_default();
            for text in step.inputs.values().flat_map(Sources::iter) {
                match Source::parse(&step.id, text)? {
                    Source::Trigger if self.trigger.is_none() => {
                        return Err(PipelineError::NoTrigger { step: step.id.clone() });
                    }
                    Source::Trigger => {}
                    Source::Output { step: from, .. } if !ids.contains(from) => {
                        return Err(PipelineError::UnknownSource { step: step.id.clone(), source: text.to_string() });
                    }
                    Source::Output { step: from, .. } => {
                        entry.insert(from);
                    }
                }
            }
        }
        // Kahn's algorithm, keeping the file's order among ready steps
        let mut done: BTreeSet<&str> = BTreeSet::new();
        let mut order = Vec::with_capacity(self.steps.len());
        while order.len() < self.steps.len() {
            let ready = self
                .steps
                .iter()
                .find(|s| !done.contains(s.id.as_str()) && reads[s.id.as_str()].iter().all(|r| done.contains(r)));
            match ready {
                Some(step) => {
                    done.insert(&step.id);
                    order.push(step);
                }
                None => {
                    let stuck = self.steps.iter().find(|s| !done.contains(s.id.as_str())).expect("a step is left");
                    return Err(PipelineError::Cycle(stuck.id.clone()));
                }
            }
        }
        Ok(order)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn step(id: &str, tool: &str, operation: &str, inputs: &[(&str, &str)]) -> Step {
        Step {
            id: id.into(),
            tool: tool.into(),
            operation: operation.into(),
            inputs: inputs.iter().map(|(port, from)| (port.to_string(), Sources::One(from.to_string()))).collect(),
            recipe: empty_object(),
            params: empty_object(),
            max_attempts: 3,
        }
    }

    pub fn spec(steps: Vec<Step>) -> PipelineSpec {
        PipelineSpec {
            trigger: Some(Trigger { kind: "raw/spikeglx".into(), watch: None }),
            steps,
            ..Default::default()
        }
    }

    #[test]
    fn reads_the_documented_toml() {
        let text = r#"
            schema_version = 1
            [trigger]
            kind = "raw/spikeglx"
            watch = { folder = "/data/incoming", pattern = "*.ap.bin" }
            [[steps]]
            id = "convert"
            tool = "neuro-convert"
            operation = "convert"
            inputs = { recording = "trigger" }
            [[steps]]
            id = "sort"
            tool = "dspk"
            operation = "sort"
            inputs = { recording = "convert.nwb", extra = ["convert.nwb", "trigger"] }
            recipe = { threshold = 5.0 }
        "#;
        let spec: PipelineSpec = toml::from_str(text).unwrap();
        let watch = spec.trigger.as_ref().unwrap().watch.as_ref().unwrap();
        assert_eq!((watch.stable_secs, watch.recursive), (30, false));
        assert_eq!(spec.steps[0].recipe, serde_json::json!({}));
        assert_eq!(spec.steps[1].inputs["extra"].iter().collect::<Vec<_>>(), ["convert.nwb", "trigger"]);
        assert_eq!(spec.steps[1].max_attempts, 3);
    }

    #[test]
    fn orders_steps_after_what_they_read() {
        let s = spec(vec![step("b", "t", "op", &[("x", "a.out")]), step("a", "t", "op", &[("x", TRIGGER)])]);
        let ids: Vec<&str> = s.order().unwrap().iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
    }

    #[test]
    fn refuses_bad_graphs() {
        let cycle = spec(vec![step("a", "t", "op", &[("x", "b.out")]), step("b", "t", "op", &[("x", "a.out")])]);
        assert!(matches!(cycle.order(), Err(PipelineError::Cycle(_))));
        let unknown = spec(vec![step("a", "t", "op", &[("x", "nope.out")])]);
        assert!(matches!(unknown.order(), Err(PipelineError::UnknownSource { .. })));
        let bad = spec(vec![step("a", "t", "op", &[("x", "nodot")])]);
        assert!(matches!(bad.order(), Err(PipelineError::BadSource { .. })));
        let mut no_trigger = spec(vec![step("a", "t", "op", &[("x", TRIGGER)])]);
        no_trigger.trigger = None;
        assert!(matches!(no_trigger.order(), Err(PipelineError::NoTrigger { .. })));
        let twice = spec(vec![step("a", "t", "op", &[]), step("a", "t", "op", &[])]);
        assert!(matches!(twice.order(), Err(PipelineError::DuplicateStep(_))));
        let newer = PipelineSpec { schema_version: SCHEMA_VERSION + 1, ..Default::default() };
        assert!(matches!(newer.order(), Err(PipelineError::TooNew { .. })));
    }

    /// The committed JSON Schema is the one these types generate: a format change shows in review.
    #[test]
    fn committed_schema_is_current() {
        let schema = serde_json::to_string_pretty(&schemars::schema_for!(PipelineSpec)).unwrap() + "\n";
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/public/schemas/pipeline.schema.json");
        if std::env::var_os("UPDATE_SCHEMAS").is_some() {
            std::fs::write(path, &schema).unwrap();
        }
        let committed = std::fs::read_to_string(path).unwrap_or_default();
        assert!(committed == schema, "{path} is stale: run the tests with UPDATE_SCHEMAS=1 and commit it");
    }
}
