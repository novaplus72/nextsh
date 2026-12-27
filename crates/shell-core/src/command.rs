use crate::context::ExecutionContext;
use shell_pipeline::{PipelineData, ShellError, Span, Value};

/// Metadata describing a command's expected arguments and flags.
#[derive(Debug, Clone, Default)]
pub struct Signature {
    pub usage: String,
    pub flags: Vec<String>,
    pub accepts_pipeline_input: bool,
}

/// Completion hint exposed by every built-in or plugin command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionSpec {
    pub value: String,
    pub description: String,
}

/// Arguments already evaluated before invoking a command.
#[derive(Debug, Clone)]
pub struct EvaluatedCall {
    pub name: String,
    pub args: Vec<Value>,
    pub span: Span,
}

impl EvaluatedCall {
    pub fn arg_string(&self, index: usize) -> Option<String> {
        self.args.get(index).map(Value::to_plain_string)
    }

    pub fn arg_int(&self, index: usize) -> Option<i64> {
        match self.args.get(index) {
            Some(Value::Int(n)) => Some(*n),
            Some(Value::String(s)) => s.parse::<i64>().ok(),
            _ => None,
        }
    }
}

/// Unified command interface shared by built-ins, user tools, and future plugins.
pub trait Command: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn signature(&self) -> Signature {
        Signature::default()
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        Vec::new()
    }
    fn run(
        &self,
        ctx: &mut ExecutionContext,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, ShellError>;
}
