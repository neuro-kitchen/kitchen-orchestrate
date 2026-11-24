use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PipelineError {
    #[error("pipeline spec version {found} is newer than this orch reads ({supported}): update orch")]
    TooNew { found: u32, supported: u32 },
    #[error("step '{0}' appears twice (or is named 'trigger')")]
    DuplicateStep(String),
    #[error("step '{step}': source '{source}' is neither 'trigger' nor '<step>.<port>'")]
    BadSource { step: String, source: String },
    #[error("step '{step}' reads '{source}', which is not a step of the pipeline")]
    UnknownSource { step: String, source: String },
    #[error("step '{step}' reads the trigger, and the pipeline has none")]
    NoTrigger { step: String },
    #[error("the pipeline has a cycle through '{0}'")]
    Cycle(String),
    #[error("step '{step}': no tool '{tool}' is registered (orch tool add)")]
    UnknownTool { step: String, tool: String },
    #[error("step '{step}': {tool} has no operation '{operation}' (it has: {known})")]
    UnknownOperation { step: String, tool: String, operation: String, known: String },
    #[error("step '{step}': {operation} has no input port '{port}'")]
    UnknownInputPort { step: String, operation: String, port: String },
    #[error("step '{step}' reads '{source}': that step's operation has no output port by that name")]
    UnknownOutputPort { step: String, source: String },
    #[error("step '{step}', port '{port}': '{source}' gives {kind}, the port takes {accepts}")]
    KindMismatch { step: String, port: String, source: String, kind: String, accepts: String },
    #[error("step '{step}': input port '{port}' is not given a source")]
    MissingInput { step: String, port: String },
    #[error("step '{step}': input port '{port}' takes one source, {given} given")]
    TooManySources { step: String, port: String, given: usize },
    #[error("{0}")]
    Invalid(String),
}

pub type PipelineResult<T> = Result<T, PipelineError>;
