pub mod builtins;
pub mod command;
pub mod context;
pub mod evaluator;

pub use command::{Command, CompletionSpec, EvaluatedCall, Signature};
pub use context::{BackgroundJob, ExecutionContext, UserFunction};
use shell_pipeline::{PipelineData, ShellError};

/// Parses and executes a source snippet inside the given session context.
pub fn execute(ctx: &mut ExecutionContext, input: &str) -> Result<PipelineData, ShellError> {
    let program = shell_lang::parse(input)?;
    evaluator::eval_program(ctx, &program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_pipeline::Value;

    #[test]
    fn evaluates_variables_and_arithmetic() {
        let mut ctx = ExecutionContext::new();
        execute(&mut ctx, "let a = 15\nlet b = 27").unwrap();
        let res = execute(&mut ctx, "echo ($a + $b)").unwrap().into_value();
        assert_eq!(res, Value::Int(42));
    }

    #[test]
    fn evaluates_immutable_var_error() {
        let mut ctx = ExecutionContext::new();
        execute(&mut ctx, "let x = 1").unwrap();
        let err = execute(&mut ctx, "let x = 2").unwrap_err();
        assert_eq!(err.code, "VAR_IMMUTABLE");
    }

    #[test]
    fn evaluates_builtin_pipeline() {
        let mut ctx = ExecutionContext::new();
        let res = execute(&mut ctx, "echo \"a\nb\nc\" | lines | length").unwrap().into_value();
        assert_eq!(res, Value::Int(3));
    }

    #[test]
    fn evaluates_if_branch() {
        let mut ctx = ExecutionContext::new();
        execute(&mut ctx, "let n = 8").unwrap();
        let res = execute(&mut ctx, "if $n > 5 { echo buyuk } else { echo kucuk }")
            .unwrap()
            .into_value();
        assert_eq!(res, Value::String("buyuk".to_string()));
    }

    #[test]
    fn evaluates_user_function_and_alias() {
        let mut ctx = ExecutionContext::new();
        execute(&mut ctx, "def add [a, b] { echo ($a + $b) }").unwrap();
        let res = execute(&mut ctx, "add 19 23").unwrap().into_value();
        assert_eq!(res, Value::Int(42));

        execute(&mut ctx, "alias greet = echo merhaba").unwrap();
        let greeted = execute(&mut ctx, "greet dunya").unwrap().into_value();
        assert_eq!(greeted, Value::String("merhaba dunya".to_string()));
    }

    #[test]
    fn evaluates_for_and_while_loops() {
        let mut ctx = ExecutionContext::new();
        let last = execute(&mut ctx, "let mut sum = 0\nfor x in [1, 2, 3, 4] { let mut sum = ($sum + $x) }\necho $sum")
            .unwrap()
            .into_value();
        assert_eq!(last, Value::Int(10));

        let w = execute(&mut ctx, "let mut i = 0\nwhile $i < 3 { let mut i = ($i + 1) }\necho $i")
            .unwrap()
            .into_value();
        assert_eq!(w, Value::Int(3));
    }
}
