//! What a chain does next. Given the triggering artifact and where each step stands, [`advance`]
//! returns the steps that can start now (every step they read has its outputs) with their inputs
//! resolved to artifacts, and whether the chain is done or failed.
//!
//! Pure: the conductor reads the chain from the database, calls this, and enqueues the runs (or
//! reuses finished ones by run key). Calling it twice with the same state plans the same runs, and
//! the database keeps one live run per step, so a repeated call adds nothing.

use std::collections::BTreeMap;

use orch_core::RunInputRef;
use orch_core::artifacts::{ArtifactId, ArtifactKind};

use crate::spec::Source;
use crate::{PipelineResult, PipelineSpec, Sources};

/// An artifact a step gave on one of its output ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub port: String,
    pub id: ArtifactId,
    pub kind: ArtifactKind,
}

/// Where a step of a chain stands (its latest run's state).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepStatus {
    /// No run yet.
    NotStarted,
    /// Queued or running.
    Live,
    /// Succeeded or reused: what it gave.
    Done(Vec<Output>),
    /// Failed for good (or cancelled): the steps after it cannot run.
    Failed,
}

/// A run to start.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub step: String,
    pub tool: String,
    pub operation: String,
    pub recipe: serde_json::Value,
    pub params: serde_json::Value,
    /// Every input, on its port.
    pub inputs: Vec<RunInputRef>,
    pub max_attempts: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainOutcome {
    /// Steps are running or still to start.
    Open,
    /// Every step has its outputs.
    Done,
    /// A step failed, or cannot run because a step it reads gave nothing on the port it needs.
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Advance {
    pub ready: Vec<Planned>,
    pub outcome: ChainOutcome,
    /// Why the chain failed, when it did.
    pub reason: Option<String>,
}

/// The next runs of a chain of `spec` started by `trigger`, given each step's status (a step
/// missing from `status` has not started).
pub fn advance(
    spec: &PipelineSpec,
    trigger: (&ArtifactId, &ArtifactKind),
    status: &BTreeMap<String, StepStatus>,
) -> PipelineResult<Advance> {
    let order = spec.order()?;
    let status_of = |id: &str| status.get(id).unwrap_or(&StepStatus::NotStarted);
    if let Some(failed) = order.iter().find(|s| *status_of(&s.id) == StepStatus::Failed) {
        return Ok(Advance {
            ready: Vec::new(),
            outcome: ChainOutcome::Failed,
            reason: Some(format!("step {} failed", failed.id)),
        });
    }
    if order.iter().all(|s| matches!(status_of(&s.id), StepStatus::Done(_))) {
        return Ok(Advance { ready: Vec::new(), outcome: ChainOutcome::Done, reason: None });
    }
    let mut ready = Vec::new();
    'steps: for step in order {
        if *status_of(&step.id) != StepStatus::NotStarted {
            continue;
        }
        let mut inputs = Vec::new();
        for (port, sources) in &step.inputs {
            let before = inputs.len();
            match resolve(&step.id, port, sources, trigger, &status_of)? {
                Some(found) => inputs.extend(found),
                // A step it reads has not finished
                None => continue 'steps,
            }
            if inputs.len() == before {
                // Finished, and gave nothing on this port: the step can never run. Optional
                // ports are the tool's to judge; the validator made every required port wired.
                return Ok(Advance {
                    ready: Vec::new(),
                    outcome: ChainOutcome::Failed,
                    reason: Some(format!("step {}: nothing arrived on input port {port}", step.id)),
                });
            }
        }
        ready.push(Planned {
            step: step.id.clone(),
            tool: step.tool.clone(),
            operation: step.operation.clone(),
            recipe: step.recipe.clone(),
            params: step.params.clone(),
            inputs,
            max_attempts: step.max_attempts,
        });
    }
    Ok(Advance { ready, outcome: ChainOutcome::Open, reason: None })
}

/// The artifacts on `port`, or none while a step it reads is not done.
fn resolve<'s>(
    step: &str,
    port: &str,
    sources: &Sources,
    trigger: (&ArtifactId, &ArtifactKind),
    status_of: &impl Fn(&str) -> &'s StepStatus,
) -> PipelineResult<Option<Vec<RunInputRef>>> {
    let mut found = Vec::new();
    for text in sources.iter() {
        match Source::parse(step, text)? {
            Source::Trigger => {
                found.push(RunInputRef { name: port.to_string(), id: trigger.0.clone(), kind: trigger.1.clone() })
            }
            Source::Output { step: from, port: out } => match status_of(from) {
                StepStatus::Done(outputs) => {
                    found.extend(outputs.iter().filter(|o| o.port == out).map(|o| RunInputRef {
                        name: port.to_string(),
                        id: o.id.clone(),
                        kind: o.kind.clone(),
                    }))
                }
                _ => return Ok(None),
            },
        }
    }
    Ok(Some(found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::tests::{spec, step};

    fn id(byte: char) -> ArtifactId {
        ArtifactId::parse(&format!("sha256:{}", byte.to_string().repeat(64))).unwrap()
    }

    fn kind(text: &str) -> ArtifactKind {
        ArtifactKind::parse(text).unwrap()
    }

    fn pipeline() -> PipelineSpec {
        spec(vec![
            step("convert", "convert", "convert", &[("recording", "trigger")]),
            step("sort", "dspk", "sort", &[("recording", "convert.nwb")]),
            step("qc", "dspk", "qc", &[("recording", "convert.nwb")]),
        ])
    }

    #[test]
    fn starts_with_the_steps_that_read_the_trigger() {
        let (trigger, raw) = (id('a'), kind("raw/spikeglx"));
        let advance = advance(&pipeline(), (&trigger, &raw), &BTreeMap::new()).unwrap();
        assert_eq!(advance.outcome, ChainOutcome::Open);
        assert_eq!(advance.ready.len(), 1);
        assert_eq!(advance.ready[0].step, "convert");
        assert_eq!(advance.ready[0].inputs, [RunInputRef { name: "recording".into(), id: trigger.clone(), kind: raw }]);
    }

    #[test]
    fn fans_out_once_a_step_is_done_and_finishes() {
        let (trigger, raw) = (id('a'), kind("raw/spikeglx"));
        let nwb = Output { port: "nwb".into(), id: id('b'), kind: kind("zarr/nwb") };
        let mut status = BTreeMap::from([("convert".to_string(), StepStatus::Done(vec![nwb.clone()]))]);
        let next = advance(&pipeline(), (&trigger, &raw), &status).unwrap();
        let steps: Vec<&str> = next.ready.iter().map(|p| p.step.as_str()).collect();
        assert_eq!(steps, ["sort", "qc"]);
        assert_eq!(next.ready[0].inputs[0].id, nwb.id);

        status.insert("sort".into(), StepStatus::Live);
        let next = advance(&pipeline(), (&trigger, &raw), &status).unwrap();
        assert_eq!(next.ready.iter().map(|p| p.step.as_str()).collect::<Vec<_>>(), ["qc"]);

        status.insert("sort".into(), StepStatus::Done(Vec::new()));
        status.insert("qc".into(), StepStatus::Done(Vec::new()));
        assert_eq!(advance(&pipeline(), (&trigger, &raw), &status).unwrap().outcome, ChainOutcome::Done);
    }

    #[test]
    fn fails_on_a_failed_step_or_a_missing_output() {
        let (trigger, raw) = (id('a'), kind("raw/spikeglx"));
        let failed = BTreeMap::from([("convert".to_string(), StepStatus::Failed)]);
        assert_eq!(advance(&pipeline(), (&trigger, &raw), &failed).unwrap().outcome, ChainOutcome::Failed);
        let empty = BTreeMap::from([("convert".to_string(), StepStatus::Done(Vec::new()))]);
        let next = advance(&pipeline(), (&trigger, &raw), &empty).unwrap();
        assert_eq!(next.outcome, ChainOutcome::Failed);
        assert!(next.reason.unwrap().contains("recording"));
    }
}
