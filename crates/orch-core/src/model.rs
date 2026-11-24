//! The model: what orch keeps about the work it does. Every type is data (serde): the database
//! stores these fields, the CLI prints them as JSON, the app and agents read the same JSON.
//!
//! | Type | What it is |
//! |---|---|
//! | [`Project`] | a body of work: its data, its pipelines, its runs |
//! | [`ToolEntry`] | a tool orch can start ([`ToolCommand`]) and what it said it does (`describe`) |
//! | [`ArtifactRecord`] | a file or store a tool reads or writes, by content id |
//! | [`ChainRecord`] | one pipeline carried out on one triggering artifact |
//! | [`RunRecord`] | one operation of one tool on given inputs: queued, run, reused |
//! | [`ReviewFlagRecord`] | something a tool asked a person to look at |

use std::path::PathBuf;

use kitchen_artifacts::{ArtifactId, ArtifactKind, ArtifactRef, RunKey, ToolRef};
use kitchen_tool::{RunReport, ToolDescription};
use serde::{Deserialize, Serialize};

use crate::{CoreError, CoreResult};

/// Seconds since the Unix epoch, now.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// A name orch uses as a key and in paths (projects, pipelines, steps, tools): 1 to 64 lowercase
/// letters, digits, `-` and `_`, starting with a letter.
pub fn check_name(what: &'static str, name: &str) -> CoreResult<()> {
    let why = if name.is_empty() || name.len() > 64 {
        Some("1 to 64 characters")
    } else if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        Some("starts with a lowercase letter")
    } else if !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        Some("only lowercase letters, digits, '-' and '_'")
    } else {
        None
    };
    match why {
        Some(why) => Err(CoreError::InvalidName { what, name: name.to_string(), why }),
        None => Ok(()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub created_unix: i64,
}

/// How a tool is started: a program and its arguments, run as it is (`dspk tool serve`), or a
/// container (`podman run --rm -i -v /data:/data ghcr.io/neuro-kitchen/dspk:0.0.14 tool serve`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCommand {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

impl ToolCommand {
    /// From the words of a command line: the first is the program.
    pub fn from_words(words: &[String]) -> CoreResult<Self> {
        let (program, args) =
            words.split_first().ok_or_else(|| CoreError::InvalidConfig("a tool command needs a program".into()))?;
        Ok(Self { program: program.clone(), args: args.to_vec() })
    }

    pub fn args(&self) -> Vec<&str> {
        self.args.iter().map(String::as_str).collect()
    }
}

/// A tool orch can start. Registered by `orch tool add`, which starts it once and keeps its
/// description; one version per name at a time (a run records the version it used).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolEntry {
    pub name: String,
    pub version: String,
    pub command: ToolCommand,
    /// The container image it runs in, when it does: part of provenance and of run keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub description: ToolDescription,
    pub registered_unix: i64,
}

impl ToolEntry {
    /// The tool as provenance and run keys name it.
    pub fn tool_ref(&self) -> ToolRef {
        ToolRef { name: self.name.clone(), version: self.version.clone(), image: self.image.clone() }
    }
}

/// Where an artifact's bytes are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Location {
    /// In orch's store, which never changes what it holds: a path under the store's root.
    Store { path: String },
    /// Where it was found (an instrument's folder), not copied: large raw data stays where it was
    /// written. Its size and modification time when it was identified; a run refuses it when they
    /// changed.
    External { path: PathBuf, bytes: u64, mtime_unix: i64 },
}

/// How an artifact came to orch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum Origin {
    /// Found by a watch (its pipeline's name) or added by hand (`manual`).
    Ingested { source: String },
    /// Written by a run, on one of its operation's output ports.
    Produced { run: i64, port: String },
}

/// A file or store orch knows, in one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactRecord {
    pub project: String,
    pub id: ArtifactId,
    pub kind: ArtifactKind,
    pub location: Location,
    pub bytes: u64,
    /// Files hashed: 1 for a file, the count of a store's files.
    pub files: u64,
    pub origin: Origin,
    pub created_unix: i64,
}

/// Text stored for a state, and back.
macro_rules! state_text {
    ($ty:ident, $what:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            pub fn parse(text: &str) -> CoreResult<Self> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(CoreError::UnknownState { what: $what, value: text.to_string() }),
                }
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

/// Where a chain is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainState {
    /// Steps are still to run.
    Open,
    /// Every step has its outputs.
    Done,
    /// A step failed for good; the steps after it will not run.
    Failed,
}

state_text!(ChainState, "chain state", { Open => "open", Done => "done", Failed => "failed" });

/// One pipeline carried out on one triggering artifact. The same artifact never starts the same
/// pipeline twice: seeing a file again changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainRecord {
    pub id: i64,
    pub project: String,
    pub pipeline: String,
    pub trigger: ArtifactId,
    pub state: ChainState,
    pub created_unix: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_unix: Option<i64>,
}

/// Where a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// Waiting for a worker.
    Queued,
    /// A worker holds it (and renews its lease while the tool runs).
    Running,
    Succeeded,
    /// Failed after its last attempt, or failed in a way another attempt cannot fix.
    Failed,
    /// Not run: a finished run with the same run key gave its outputs.
    Reused,
    Cancelled,
}

state_text!(RunState, "run state", {
    Queued => "queued",
    Running => "running",
    Succeeded => "succeeded",
    Failed => "failed",
    Reused => "reused",
    Cancelled => "cancelled",
});

impl RunState {
    /// Nothing more happens to it.
    pub fn is_terminal(&self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }

    /// Its outputs exist.
    pub fn has_outputs(&self) -> bool {
        matches!(self, Self::Succeeded | Self::Reused)
    }
}

/// An input of a run: the artifact on one of the operation's input ports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunInputRef {
    /// The input port.
    pub name: String,
    pub id: ArtifactId,
    pub kind: ArtifactKind,
}

/// One operation of one tool on given inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: i64,
    pub project: String,
    /// The chain it belongs to; none for a run started by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain: Option<i64>,
    /// The pipeline step it carries out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    pub tool: String,
    pub tool_version: String,
    pub operation: String,
    pub recipe: serde_json::Value,
    pub params: serde_json::Value,
    pub inputs: Vec<RunInputRef>,
    /// What decides its result (kitchen-artifacts `RunKey`): a succeeded run with the same key is
    /// reused instead of run again.
    pub run_key: RunKey,
    pub state: RunState,
    pub attempts: i32,
    pub max_attempts: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// For a reused run: the run whose outputs it took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reused_from: Option<i64>,
    /// What the tool reported, once it finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<RunReport>,
    pub created_unix: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_unix: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_unix: Option<i64>,
}

impl RunRecord {
    /// The inputs as provenance names them.
    pub fn input_refs(&self) -> Vec<ArtifactRef> {
        self.inputs
            .iter()
            .map(|i| ArtifactRef { id: i.id.clone(), kind: i.kind.clone(), name: i.name.clone() })
            .collect()
    }
}

/// Something a tool asked a person to look at (kitchen-tool `ReviewFlag`), until someone does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFlagRecord {
    pub id: i64,
    pub run: i64,
    /// The output port it is about, if one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    pub reason: String,
    pub resolved: bool,
    pub created_unix: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked() {
        assert!(check_name("project", "mouse-v1_2").is_ok());
        for bad in ["", "Mouse", "1st", "a b", "a/b", &"a".repeat(65)] {
            assert!(check_name("project", bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn states_round_trip_as_text() {
        for state in [
            RunState::Queued,
            RunState::Running,
            RunState::Succeeded,
            RunState::Failed,
            RunState::Reused,
            RunState::Cancelled,
        ] {
            assert_eq!(RunState::parse(state.as_str()).unwrap(), state);
            assert_eq!(serde_json::to_value(state).unwrap(), state.as_str());
        }
        assert!(RunState::parse("paused").is_err());
        assert_eq!(ChainState::parse("done").unwrap(), ChainState::Done);
    }

    #[test]
    fn tool_commands_come_from_words() {
        let words: Vec<String> = ["dspk", "tool", "serve"].map(String::from).into();
        let command = ToolCommand::from_words(&words).unwrap();
        assert_eq!(command.program, "dspk");
        assert_eq!(command.args(), ["tool", "serve"]);
        assert!(ToolCommand::from_words(&[]).is_err());
    }
}
