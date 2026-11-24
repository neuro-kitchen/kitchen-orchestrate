//! A spec's wiring, checked against the registered tools' descriptions: every step's tool and
//! operation exist, every input port is one the operation has and is given what it accepts, every
//! port that is not optional has a source. Recipes are the tools' to check (`validate` request).

use std::collections::BTreeMap;

use orch_core::artifacts::ArtifactKind;
use orch_core::check_name;
use orch_core::tool::{Operation, ToolDescription};

use crate::spec::Source;
use crate::{PipelineError, PipelineResult, PipelineSpec, Step};

/// Checks `spec` against `tools` (by name), and returns each step's operation.
pub fn validate<'t>(
    spec: &PipelineSpec,
    tools: &'t BTreeMap<String, ToolDescription>,
) -> PipelineResult<BTreeMap<String, &'t Operation>> {
    let order = spec.order()?;
    let trigger_kind = match &spec.trigger {
        Some(trigger) => Some(ArtifactKind::parse(&trigger.kind).map_err(|e| PipelineError::Invalid(e.to_string()))?),
        None => None,
    };
    let mut operations: BTreeMap<String, &Operation> = BTreeMap::new();
    for step in order {
        check_name("step", &step.id).map_err(|e| PipelineError::Invalid(e.to_string()))?;
        let operation = operation(step, tools)?;
        for (port_name, sources) in &step.inputs {
            let port = operation.inputs.iter().find(|p| &p.name == port_name).ok_or_else(|| {
                PipelineError::UnknownInputPort {
                    step: step.id.clone(),
                    operation: operation.name.clone(),
                    port: port_name.clone(),
                }
            })?;
            let given = sources.iter().count();
            if given > 1 && !port.many {
                return Err(PipelineError::TooManySources { step: step.id.clone(), port: port_name.clone(), given });
            }
            for text in sources.iter() {
                let kind = match Source::parse(&step.id, text)? {
                    Source::Trigger => trigger_kind.clone().expect("order() refuses the trigger without one"),
                    Source::Output { step: from, port: out } => {
                        operations[from].outputs.iter().find(|o| o.name == out).map(|o| o.kind.clone()).ok_or_else(
                            || PipelineError::UnknownOutputPort { step: step.id.clone(), source: text.to_string() },
                        )?
                    }
                };
                if !port.accepts.iter().any(|pattern| pattern.matches(&kind)) {
                    return Err(PipelineError::KindMismatch {
                        step: step.id.clone(),
                        port: port_name.clone(),
                        source: text.to_string(),
                        kind: kind.to_string(),
                        accepts: port.accepts.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" or "),
                    });
                }
            }
        }
        if let Some(port) = operation.inputs.iter().find(|p| !p.optional && !step.inputs.contains_key(&p.name)) {
            return Err(PipelineError::MissingInput { step: step.id.clone(), port: port.name.clone() });
        }
        operations.insert(step.id.clone(), operation);
    }
    Ok(operations)
}

fn operation<'t>(step: &Step, tools: &'t BTreeMap<String, ToolDescription>) -> PipelineResult<&'t Operation> {
    let tool = tools
        .get(&step.tool)
        .ok_or_else(|| PipelineError::UnknownTool { step: step.id.clone(), tool: step.tool.clone() })?;
    tool.operation(&step.operation).ok_or_else(|| PipelineError::UnknownOperation {
        step: step.id.clone(),
        tool: step.tool.clone(),
        operation: step.operation.clone(),
        known: tool.operations.iter().map(|o| o.name.as_str()).collect::<Vec<_>>().join(", "),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::spec::tests::{spec, step};

    /// Two tools: a converter (raw/* → zarr/nwb) and a sorter (zarr/nwb → zarr/sorting,
    /// table/parquet).
    pub fn tools() -> BTreeMap<String, ToolDescription> {
        let convert = serde_json::json!({
            "name": "convert", "version": "0.1.0", "tool_protocol": 1,
            "operations": [{
                "name": "convert", "summary": "",
                "inputs": [{"name": "recording", "accepts": ["raw/*"]}],
                "outputs": [{"name": "nwb", "kind": "zarr/nwb"}]
            }]
        });
        let sort = serde_json::json!({
            "name": "dspk", "version": "0.0.14", "tool_protocol": 1,
            "operations": [{
                "name": "sort", "summary": "",
                "inputs": [{"name": "recording", "accepts": ["zarr/nwb"]},
                           {"name": "probe", "accepts": ["file/json"], "optional": true}],
                "outputs": [{"name": "sorting", "kind": "zarr/sorting"}, {"name": "units", "kind": "table/parquet"}]
            }]
        });
        [("convert", convert), ("dspk", sort)]
            .into_iter()
            .map(|(name, json)| (name.to_string(), serde_json::from_value(json).expect("a tool description")))
            .collect()
    }

    #[test]
    fn accepts_a_well_wired_pipeline() {
        let s = spec(vec![
            step("convert", "convert", "convert", &[("recording", "trigger")]),
            step("sort", "dspk", "sort", &[("recording", "convert.nwb")]),
        ]);
        let tools = tools();
        let operations = validate(&s, &tools).unwrap();
        assert_eq!(operations["sort"].name, "sort");
    }

    #[test]
    fn refuses_wrong_kinds_ports_and_tools() {
        let tools = tools();
        let wrong_kind = spec(vec![step("sort", "dspk", "sort", &[("recording", "trigger")])]);
        assert!(matches!(validate(&wrong_kind, &tools), Err(PipelineError::KindMismatch { .. })));
        let missing = spec(vec![step("convert", "convert", "convert", &[])]);
        assert!(matches!(validate(&missing, &tools), Err(PipelineError::MissingInput { .. })));
        let no_port = spec(vec![
            step("convert", "convert", "convert", &[("recording", "trigger")]),
            step("sort", "dspk", "sort", &[("recording", "convert.spikes")]),
        ]);
        assert!(matches!(validate(&no_port, &tools), Err(PipelineError::UnknownOutputPort { .. })));
        let no_tool = spec(vec![step("x", "lucem", "segment", &[])]);
        assert!(matches!(validate(&no_tool, &tools), Err(PipelineError::UnknownTool { .. })));
        let no_op = spec(vec![step("x", "dspk", "detect", &[])]);
        assert!(matches!(validate(&no_op, &tools), Err(PipelineError::UnknownOperation { .. })));
    }
}
