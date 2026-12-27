use crate::ast::{BinaryOp, CommandCall, Expr, Pipeline, Program, Statement};
use crate::lexer::{Token, TokenKind};
use shell_pipeline::{ShellError, Span};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse_program(&mut self) -> Result<Program, ShellError> {
        let mut statements = Vec::new();
        self.skip_separators();
        while !self.is_at_end() && !self.check(&TokenKind::RBrace) {
            statements.push(self.parse_statement()?);
            self.skip_separators();
        }
        Ok(Program { statements })
    }

    fn parse_statement(&mut self) -> Result<Statement, ShellError> {
        if let TokenKind::Word(w) = &self.peek().kind {
            match w.as_str() {
                "let" => return self.parse_let(),
                "alias" => return self.parse_alias(),
                "def" => return self.parse_def(),
                "for" => return self.parse_for(),
                "while" => return self.parse_while(),
                _ => {}
            }
        }
        let pipe = self.parse_pipeline()?;
        Ok(Statement::Pipeline(pipe))
    }

    fn parse_let(&mut self) -> Result<Statement, ShellError> {
        let start = self.advance().span.start;
        let mut mutable = false;
        if let TokenKind::Word(w) = &self.peek().kind {
            if w == "mut" {
                mutable = true;
                self.advance();
            }
        }
        let name = match self.advance().kind.clone() {
            TokenKind::Word(n) => n,
            other => {
                return Err(ShellError::new(
                    "PARSE_LET_NAME",
                    format!("`let` sonrasında değişken adı bekleniyordu, `{:?}` bulundu", other),
                )
                .with_span(self.previous().span));
            }
        };
        if !self.check(&TokenKind::Equals) {
            return Err(ShellError::new("PARSE_LET_EQ", "`let` tanımında `=` bekleniyordu")
                .with_span(self.peek().span)
                .with_help("Örnek: `let name = \"ali\"`"));
        }
        self.advance();
        let value = self.parse_expr()?;
        let end = value.span().end;
        Ok(Statement::Let {
            name,
            mutable,
            value,
            span: Span::new(start, end),
        })
    }

    fn parse_alias(&mut self) -> Result<Statement, ShellError> {
        let start = self.advance().span.start; // consume `alias`
        let name = match self.advance().kind.clone() {
            TokenKind::Word(n) => n,
            other => {
                return Err(ShellError::new(
                    "PARSE_ALIAS_NAME",
                    format!("`alias` sonrasında ad bekleniyordu, `{:?}` bulundu", other),
                )
                .with_span(self.previous().span));
            }
        };
        if !self.check(&TokenKind::Equals) {
            return Err(ShellError::new("PARSE_ALIAS_EQ", "`alias` tanımında `=` bekleniyordu")
                .with_span(self.peek().span)
                .with_help("Örnek: `alias ll = ls -la`"));
        }
        self.advance();
        let mut target = Vec::new();
        let mut end = self.previous().span.end;
        while !self.is_at_end() && !self.check_separator() && !self.check(&TokenKind::RBrace) {
            let tok = self.advance().clone();
            end = tok.span.end;
            match tok.kind {
                TokenKind::Word(w) | TokenKind::StringLit(w) => target.push(w),
                TokenKind::Var(v) => target.push(format!("${}", v)),
                other => {
                    return Err(ShellError::new(
                        "PARSE_ALIAS_TARGET",
                        format!("Geçersiz alias hedef belirteci: `{:?}`", other),
                    )
                    .with_span(tok.span));
                }
            }
        }
        if target.is_empty() {
            return Err(ShellError::new("PARSE_ALIAS_EMPTY", "Alias hedef komutu boş olamaz")
                .with_span(Span::new(start, end)));
        }
        Ok(Statement::Alias {
            name,
            target,
            span: Span::new(start, end),
        })
    }

    fn parse_def(&mut self) -> Result<Statement, ShellError> {
        let start = self.advance().span.start; // consume `def`
        let name = match self.advance().kind.clone() {
            TokenKind::Word(n) => n,
            other => {
                return Err(ShellError::new(
                    "PARSE_DEF_NAME",
                    format!("`def` sonrasında fonksiyon adı bekleniyordu, `{:?}` bulundu", other),
                )
                .with_span(self.previous().span));
            }
        };
        let mut params = Vec::new();
        if self.check(&TokenKind::LBracket) {
            self.advance();
            while !self.is_at_end() && !self.check(&TokenKind::RBracket) {
                match self.advance().kind.clone() {
                    TokenKind::Word(p) => params.push(p),
                    other => {
                        return Err(ShellError::new(
                            "PARSE_DEF_PARAM",
                            format!("Parametre adı bekleniyordu, `{:?}` bulundu", other),
                        )
                        .with_span(self.previous().span));
                    }
                }
                if self.check(&TokenKind::Comma) {
                    self.advance();
                }
            }
            if !self.check(&TokenKind::RBracket) {
                return Err(ShellError::new("PARSE_DEF_RBRACKET", "Parametre listesini kapatmak için `]` bekleniyordu")
                    .with_span(self.peek().span));
            }
            self.advance();
        }
        let body = self.parse_block()?;
        let end = self.previous().span.end;
        Ok(Statement::Def {
            name,
            params,
            body,
            span: Span::new(start, end),
        })
    }

    fn parse_for(&mut self) -> Result<Statement, ShellError> {
        let start = self.advance().span.start; // consume `for`
        let var_name = match self.advance().kind.clone() {
            TokenKind::Word(n) => n,
            other => {
                return Err(ShellError::new(
                    "PARSE_FOR_VAR",
                    format!("`for` sonrasında döngü değişkeni bekleniyordu, `{:?}` bulundu", other),
                )
                .with_span(self.previous().span));
            }
        };
        if !matches!(&self.peek().kind, TokenKind::Word(w) if w == "in") {
            return Err(ShellError::new("PARSE_FOR_IN", "`for` döngüsünde `in` anahtar kelimesi bekleniyordu")
                .with_span(self.peek().span)
                .with_help("Örnek: `for x in [1, 2, 3] { echo $x }`"));
        }
        self.advance();
        let iterable = self.parse_expr()?;
        let body = self.parse_block()?;
        let end = self.previous().span.end;
        Ok(Statement::For {
            var_name,
            iterable,
            body,
            span: Span::new(start, end),
        })
    }

    fn parse_while(&mut self) -> Result<Statement, ShellError> {
        let start = self.advance().span.start; // consume `while`
        let condition = self.parse_expr()?;
        let body = self.parse_block()?;
        let end = self.previous().span.end;
        Ok(Statement::While {
            condition,
            body,
            span: Span::new(start, end),
        })
    }

    fn parse_pipeline(&mut self) -> Result<Pipeline, ShellError> {
        let first = self.parse_command_call()?;
        let start = first.span.start;
        let mut end = first.span.end;
        let mut stages = vec![first];

        while self.check(&TokenKind::Pipe) {
            let pipe_span = self.advance().span;
            if self.is_at_end() || self.check_separator() || self.check(&TokenKind::RBrace) {
                return Err(ShellError::new("PARSE_EMPTY_PIPE", "Boru (`|`) sonrasında bir komut bekleniyordu")
                    .with_span(pipe_span)
                    .with_help("Boru operatöründen sonra komut yazın veya `|` işaretini kaldırın."));
            }
            let next = self.parse_command_call()?;
            end = next.span.end;
            stages.push(next);
        }

        Ok(Pipeline {
            stages,
            span: Span::new(start, end),
        })
    }

    fn parse_command_call(&mut self) -> Result<CommandCall, ShellError> {
        if let TokenKind::Word(w) = &self.peek().kind {
            if w == "if" {
                let if_expr = self.parse_if_expr()?;
                let span = if_expr.span();
                return Ok(CommandCall {
                    name: if_expr,
                    args: Vec::new(),
                    span,
                });
            }
        }

        let name = self.parse_atom()?;
        let start = name.span().start;
        let mut end = name.span().end;
        let mut args = Vec::new();

        while !self.is_at_end()
            && !self.check(&TokenKind::Pipe)
            && !self.check_separator()
            && !self.check(&TokenKind::RBrace)
        {
            let arg = self.parse_atom()?;
            end = arg.span().end;
            args.push(arg);
        }

        Ok(CommandCall {
            name,
            args,
            span: Span::new(start, end),
        })
    }

    fn parse_if_expr(&mut self) -> Result<Expr, ShellError> {
        let start = self.advance().span.start; // consume `if`
        let condition = self.parse_expr()?;
        let then_block = self.parse_block()?;
        let mut end = self.previous().span.end;
        let else_block = if matches!(&self.peek().kind, TokenKind::Word(w) if w == "else") {
            self.advance();
            let blk = self.parse_block()?;
            end = self.previous().span.end;
            Some(blk)
        } else {
            None
        };
        Ok(Expr::If {
            condition: Box::new(condition),
            then_block,
            else_block,
            span: Span::new(start, end),
        })
    }

    fn parse_block(&mut self) -> Result<Program, ShellError> {
        if !self.check(&TokenKind::LBrace) {
            return Err(ShellError::new("PARSE_EXPECT_LBRACE", "Blok başlangıcı için `{` bekleniyordu")
                .with_span(self.peek().span));
        }
        self.advance();
        let prog = self.parse_program()?;
        if !self.check(&TokenKind::RBrace) {
            return Err(ShellError::new("PARSE_EXPECT_RBRACE", "Bloğu kapatmak için `}` bekleniyordu")
                .with_span(self.peek().span));
        }
        self.advance();
        Ok(prog)
    }

    fn parse_expr(&mut self) -> Result<Expr, ShellError> {
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, ShellError> {
        let mut expr = self.parse_additive()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::NotEq => BinaryOp::NotEq,
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::LtEq => BinaryOp::LtEq,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::GtEq => BinaryOp::GtEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_additive()?;
            let span = Span::new(expr.span().start, right.span().end);
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
                span,
            };
        }
        Ok(expr)
    }

    fn parse_additive(&mut self) -> Result<Expr, ShellError> {
        let mut expr = self.parse_multiplicative()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            let span = Span::new(expr.span().start, right.span().end);
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
                span,
            };
        }
        Ok(expr)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, ShellError> {
        let mut expr = self.parse_atom()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                _ => break,
            };
            self.advance();
            let right = self.parse_atom()?;
            let span = Span::new(expr.span().start, right.span().end);
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
                span,
            };
        }
        Ok(expr)
    }

    fn parse_atom(&mut self) -> Result<Expr, ShellError> {
        let tok = self.advance().clone();
        match tok.kind {
            TokenKind::StringLit(s) => Ok(Expr::LiteralString(s, tok.span)),
            TokenKind::Var(name) => Ok(Expr::Var(name, tok.span)),
            TokenKind::Word(w) => Ok(classify_word(w, tok.span)),
            TokenKind::EqEq => Ok(Expr::Word("==".to_string(), tok.span)),
            TokenKind::NotEq => Ok(Expr::Word("!=".to_string(), tok.span)),
            TokenKind::Lt => Ok(Expr::Word("<".to_string(), tok.span)),
            TokenKind::LtEq => Ok(Expr::Word("<=".to_string(), tok.span)),
            TokenKind::Gt => Ok(Expr::Word(">".to_string(), tok.span)),
            TokenKind::GtEq => Ok(Expr::Word(">=".to_string(), tok.span)),
            TokenKind::LBracket => {
                let mut items = Vec::new();
                while !self.is_at_end() && !self.check(&TokenKind::RBracket) {
                    items.push(self.parse_expr()?);
                    if self.check(&TokenKind::Comma) {
                        self.advance();
                    }
                }
                if !self.check(&TokenKind::RBracket) {
                    return Err(ShellError::new("PARSE_EXPECT_RBRACKET", "Listeyi kapatmak için `]` bekleniyordu")
                        .with_span(tok.span));
                }
                let end = self.advance().span.end;
                Ok(Expr::List(items, Span::new(tok.span.start, end)))
            }
            TokenKind::LParen => {
                let expr = self.parse_expr()?;
                if !self.check(&TokenKind::RParen) {
                    return Err(ShellError::new("PARSE_EXPECT_RPAREN", "Parantezi kapatmak için `)` bekleniyordu")
                        .with_span(tok.span));
                }
                self.advance();
                Ok(expr)
            }
            TokenKind::LBrace => {
                self.pos -= 1;
                let start = self.peek().span.start;
                let blk = self.parse_block()?;
                let end = self.previous().span.end;
                Ok(Expr::Block(blk, Span::new(start, end)))
            }
            other => Err(ShellError::new(
                "PARSE_UNEXPECTED",
                format!("Beklenmeyen belirteç: `{:?}`", other),
            )
            .with_span(tok.span)),
        }
    }

    fn skip_separators(&mut self) {
        while self.check_separator() {
            self.advance();
        }
    }

    fn check_separator(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semicolon)
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn previous(&self) -> &Token {
        let idx = self.pos.saturating_sub(1);
        &self.tokens[idx]
    }

    fn advance(&mut self) -> &Token {
        if !self.is_at_end() {
            self.pos += 1;
        }
        self.previous()
    }

    fn is_at_end(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }
}

fn classify_word(word: String, span: Span) -> Expr {
    if word == "true" {
        return Expr::Bool(true, span);
    }
    if word == "false" {
        return Expr::Bool(false, span);
    }
    if word == "null" {
        return Expr::Null(span);
    }
    if let Ok(n) = word.parse::<i64>() {
        return Expr::Int(n, span);
    }
    if word.contains('.') {
        if let Ok(f) = word.parse::<f64>() {
            return Expr::Float(f, span);
        }
    }
    Expr::Word(word, span)
}
