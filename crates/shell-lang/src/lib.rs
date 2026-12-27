pub mod ast;
pub mod lexer;
pub mod parser;

use ast::Program;
use shell_pipeline::ShellError;

/// Convenience entry point that lexes and parses source text into an AST `Program`.
pub fn parse(input: &str) -> Result<Program, ShellError> {
    let tokens = lexer::tokenize(input)?;
    let mut parser = parser::Parser::new(tokens);
    parser.parse_program()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BinaryOp, Expr, Statement};

    #[test]
    fn parses_let_and_pipeline() {
        let prog = parse("let x = 10\necho $x | wc -l").unwrap();
        assert_eq!(prog.statements.len(), 2);

        match &prog.statements[0] {
            Statement::Let { name, mutable, value, .. } => {
                assert_eq!(name, "x");
                assert!(!mutable);
                assert!(matches!(value, Expr::Int(10, _)));
            }
            _ => panic!("expected Let statement"),
        }

        match &prog.statements[1] {
            Statement::Pipeline(pipe) => {
                assert_eq!(pipe.stages.len(), 2);
                assert!(matches!(&pipe.stages[0].name, Expr::Word(w, _) if w == "echo"));
                assert!(matches!(&pipe.stages[1].name, Expr::Word(w, _) if w == "wc"));
            }
            _ => panic!("expected Pipeline statement"),
        }
    }

    #[test]
    fn parses_if_expression_with_comparison() {
        let prog = parse("if $count > 3 { echo ok } else { echo low }").unwrap();
        assert_eq!(prog.statements.len(), 1);
        match &prog.statements[0] {
            Statement::Pipeline(pipe) => match &pipe.stages[0].name {
                Expr::If { condition, else_block, .. } => {
                    assert!(matches!(condition.as_ref(), Expr::Binary { op: BinaryOp::Gt, .. }));
                    assert!(else_block.is_some());
                }
                _ => panic!("expected If expression"),
            },
            _ => panic!("expected Pipeline statement"),
        }
    }

    #[test]
    fn reports_unclosed_quote() {
        let err = parse("echo \"merhaba").unwrap_err();
        assert_eq!(err.code, "LEX_UNCLOSED_STR");
    }

    #[test]
    fn reports_trailing_pipe() {
        let err = parse("ls |").unwrap_err();
        assert_eq!(err.code, "PARSE_EMPTY_PIPE");
    }
}
