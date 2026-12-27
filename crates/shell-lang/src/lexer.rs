use shell_pipeline::{ShellError, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Word(String),
    StringLit(String),
    Var(String),
    Pipe,
    Semicolon,
    Newline,
    Equals,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Plus,
    Minus,
    Star,
    Slash,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Comma,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, ShellError> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        match ch {
            ' ' | '\t' | '\r' => {
                i += ch_len;
            }
            '\n' => {
                tokens.push(Token {
                    kind: TokenKind::Newline,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '#' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            '|' => {
                tokens.push(Token {
                    kind: TokenKind::Pipe,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            ';' => {
                tokens.push(Token {
                    kind: TokenKind::Semicolon,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '{' => {
                tokens.push(Token {
                    kind: TokenKind::LBrace,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '}' => {
                tokens.push(Token {
                    kind: TokenKind::RBrace,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '[' => {
                tokens.push(Token {
                    kind: TokenKind::LBracket,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            ']' => {
                tokens.push(Token {
                    kind: TokenKind::RBracket,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '(' => {
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            ')' => {
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            ',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '=' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    tokens.push(Token {
                        kind: TokenKind::EqEq,
                        span: Span::new(i, i + 2),
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Equals,
                        span: Span::new(i, i + 1),
                    });
                    i += 1;
                }
            }
            '!' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(Token {
                    kind: TokenKind::NotEq,
                    span: Span::new(i, i + 2),
                });
                i += 2;
            }
            '<' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    tokens.push(Token {
                        kind: TokenKind::LtEq,
                        span: Span::new(i, i + 2),
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Lt,
                        span: Span::new(i, i + 1),
                    });
                    i += 1;
                }
            }
            '>' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    tokens.push(Token {
                        kind: TokenKind::GtEq,
                        span: Span::new(i, i + 2),
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Gt,
                        span: Span::new(i, i + 1),
                    });
                    i += 1;
                }
            }
            '+' => {
                tokens.push(Token {
                    kind: TokenKind::Plus,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '*' => {
                tokens.push(Token {
                    kind: TokenKind::Star,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            '-' => {
                // Keep CLI flags like -l, --help, or negative numbers attached as a Word.
                let next = input.get(i + 1..).and_then(|s| s.chars().next());
                if matches!(next, Some(c) if !c.is_whitespace() && !is_delimiter(c)) {
                    let start = i;
                    i += 1;
                    while i < bytes.len() {
                        let c = input[i..].chars().next().unwrap();
                        if c.is_whitespace() || is_delimiter(c) {
                            break;
                        }
                        i += c.len_utf8();
                    }
                    tokens.push(Token {
                        kind: TokenKind::Word(input[start..i].to_string()),
                        span: Span::new(start, i),
                    });
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Minus,
                        span: Span::new(i, i + 1),
                    });
                    i += 1;
                }
            }
            '/' => {
                // Distinguish absolute/relative paths like /usr/bin/ls from standalone `/` operator.
                let prev_is_word = matches!(tokens.last().map(|t| &t.kind), Some(TokenKind::Word(_) | TokenKind::Var(_)));
                let next = input.get(i + 1..).and_then(|s| s.chars().next());
                if !prev_is_word && matches!(next, Some(c) if !c.is_whitespace() && !is_delimiter(c)) {
                    let start = i;
                    while i < bytes.len() {
                        let c = input[i..].chars().next().unwrap();
                        if c.is_whitespace() || is_delimiter(c) {
                            break;
                        }
                        i += c.len_utf8();
                    }
                    tokens.push(Token {
                        kind: TokenKind::Word(input[start..i].to_string()),
                        span: Span::new(start, i),
                    });
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Slash,
                        span: Span::new(i, i + 1),
                    });
                    i += 1;
                }
            }
            '\'' => {
                let start = i;
                i += 1;
                let content_start = i;
                while i < bytes.len() && bytes[i] != b'\'' {
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err(ShellError::new("LEX_UNCLOSED_STR", "Kapatılmamış tek tırnaklı metin")
                        .with_span(Span::new(start, input.len()))
                        .with_help("Metni kapatmak için sonuna `'` ekleyin."));
                }
                let val = input[content_start..i].to_string();
                i += 1;
                tokens.push(Token {
                    kind: TokenKind::StringLit(val),
                    span: Span::new(start, i),
                });
            }
            '"' => {
                let start = i;
                i += 1;
                let mut val = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    let c = input[i..].chars().next().unwrap();
                    i += c.len_utf8();
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        if i >= bytes.len() {
                            break;
                        }
                        let esc = input[i..].chars().next().unwrap();
                        i += esc.len_utf8();
                        match esc {
                            'n' => val.push('\n'),
                            't' => val.push('\t'),
                            'r' => val.push('\r'),
                            '\\' => val.push('\\'),
                            '"' => val.push('"'),
                            '$' => val.push('$'),
                            other => {
                                val.push('\\');
                                val.push(other);
                            }
                        }
                    } else {
                        val.push(c);
                    }
                }
                if !closed {
                    return Err(ShellError::new("LEX_UNCLOSED_STR", "Kapatılmamış çift tırnaklı metin")
                        .with_span(Span::new(start, input.len()))
                        .with_help("Metni kapatmak için sonuna `\"` ekleyin."));
                }
                tokens.push(Token {
                    kind: TokenKind::StringLit(val),
                    span: Span::new(start, i),
                });
            }
            '$' => {
                let start = i;
                i += 1;
                let name_start = i;
                while i < bytes.len() {
                    let c = input[i..].chars().next().unwrap();
                    if c.is_alphanumeric() || c == '_' || c == '.' {
                        i += c.len_utf8();
                    } else {
                        break;
                    }
                }
                if i == name_start {
                    return Err(ShellError::new("LEX_EMPTY_VAR", "`$` sonrasında değişken adı bekleniyordu")
                        .with_span(Span::new(start, i))
                        .with_help("Örnek kullanım: `$name` veya `$env.HOME`"));
                }
                tokens.push(Token {
                    kind: TokenKind::Var(input[name_start..i].to_string()),
                    span: Span::new(start, i),
                });
            }
            _ => {
                let start = i;
                while i < bytes.len() {
                    let c = input[i..].chars().next().unwrap();
                    if c.is_whitespace() || is_delimiter(c) {
                        break;
                    }
                    i += c.len_utf8();
                }
                tokens.push(Token {
                    kind: TokenKind::Word(input[start..i].to_string()),
                    span: Span::new(start, i),
                });
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(input.len(), input.len()),
    });
    Ok(tokens)
}

fn is_delimiter(c: char) -> bool {
    matches!(
        c,
        '|' | ';' | '\n' | '{' | '}' | '[' | ']' | '(' | ')' | ',' | '=' | '!' | '<' | '>' | '+' | '*' | '\'' | '"'
    )
}
