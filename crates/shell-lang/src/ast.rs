use shell_pipeline::Span;

/// A complete program parsed into a sequence of statements.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Let {
        name: String,
        mutable: bool,
        value: Expr,
        span: Span,
    },
    Alias {
        name: String,
        target: Vec<String>,
        span: Span,
    },
    Def {
        name: String,
        params: Vec<String>,
        body: Program,
        span: Span,
    },
    For {
        var_name: String,
        iterable: Expr,
        body: Program,
        span: Span,
    },
    While {
        condition: Expr,
        body: Program,
        span: Span,
    },
    Pipeline(Pipeline),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pipeline {
    pub stages: Vec<CommandCall>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommandCall {
    pub name: Expr,
    pub args: Vec<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    LiteralString(String, Span),
    Int(i64, Span),
    Float(f64, Span),
    Bool(bool, Span),
    Null(Span),
    Var(String, Span),
    Word(String, Span),
    List(Vec<Expr>, Span),
    Block(Program, Span),
    If {
        condition: Box<Expr>,
        then_block: Program,
        else_block: Option<Program>,
        span: Span,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::LiteralString(_, s)
            | Expr::Int(_, s)
            | Expr::Float(_, s)
            | Expr::Bool(_, s)
            | Expr::Null(s)
            | Expr::Var(_, s)
            | Expr::Word(_, s)
            | Expr::List(_, s)
            | Expr::Block(_, s)
            | Expr::If { span: s, .. }
            | Expr::Binary { span: s, .. } => *s,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
}
