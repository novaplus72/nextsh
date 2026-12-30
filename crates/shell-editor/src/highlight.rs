use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Json,
    Toml,
    Yaml,
    Shell,
    Markdown,
    C,
    Html,
    Css,
    Plain,
}

impl Language {
    pub fn from_path(path: Option<&Path>) -> Self {
        let ext = path
            .and_then(Path::extension)
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        match ext.as_deref() {
            Some("rs") => Self::Rust,
            Some("py") | Some("pyi") => Self::Python,
            Some("js") | Some("mjs") | Some("cjs") | Some("jsx") => Self::JavaScript,
            Some("ts") | Some("mts") | Some("cts") | Some("tsx") => Self::TypeScript,
            Some("json") | Some("jsonc") => Self::Json,
            Some("toml") => Self::Toml,
            Some("yml") | Some("yaml") => Self::Yaml,
            Some("sh") | Some("bash") | Some("zsh") | Some("fish") | Some("nsh") => Self::Shell,
            Some("md") | Some("markdown") => Self::Markdown,
            Some("c") | Some("h") | Some("cpp") | Some("hpp") | Some("cc") => Self::C,
            Some("html") | Some("htm") | Some("xml") => Self::Html,
            Some("css") | Some("scss") => Self::Css,
            _ => Self::Plain,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::JavaScript => "JS",
            Self::TypeScript => "TS",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Yaml => "YAML",
            Self::Shell => "Shell",
            Self::Markdown => "Markdown",
            Self::C => "C/C++",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Plain => "Text",
        }
    }

    pub fn line_comment(self) -> Option<&'static str> {
        match self {
            Self::Rust | Self::JavaScript | Self::TypeScript | Self::C | Self::Css => Some("//"),
            Self::Python | Self::Toml | Self::Yaml | Self::Shell => Some("#"),
            _ => None,
        }
    }

    fn has_block_comments(self) -> bool {
        matches!(
            self,
            Self::Rust | Self::JavaScript | Self::TypeScript | Self::C | Self::Css
        )
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else",
                "enum", "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
                "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
                "trait", "type", "unsafe", "use", "where", "while",
            ],
            Self::Python => &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
                "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
                "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
                "try", "while", "with", "yield",
            ],
            Self::JavaScript | Self::TypeScript => &[
                "async", "await", "break", "case", "catch", "class", "const", "continue",
                "default", "delete", "do", "else", "enum", "export", "extends", "finally", "for",
                "function", "if", "implements", "import", "in", "instanceof", "interface", "let",
                "new", "of", "return", "super", "switch", "this", "throw", "try", "type", "typeof",
                "var", "void", "while", "yield",
            ],
            Self::Shell => &[
                "if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac",
                "in", "let", "def", "alias", "export", "source", "return", "break", "continue",
                "where", "sort-by", "select", "from", "to",
            ],
            Self::C => &[
                "auto", "break", "case", "class", "const", "continue", "default", "do", "else",
                "enum", "extern", "for", "goto", "if", "inline", "namespace", "private", "public",
                "return", "sizeof", "static", "struct", "switch", "template", "typedef", "union",
                "virtual", "volatile", "while",
            ],
            _ => &[],
        }
    }

    fn types_or_literals(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &[
                "bool", "char", "str", "String", "Vec", "Option", "Result", "Some", "None", "Ok",
                "Err", "Box", "Arc", "Rc", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16",
                "u32", "u64", "u128", "usize", "f32", "f64", "true", "false",
            ],
            Self::Python => &[
                "True", "False", "None", "int", "float", "str", "bool", "list", "dict", "set",
                "tuple",
            ],
            Self::JavaScript | Self::TypeScript => &[
                "true", "false", "null", "undefined", "number", "string", "boolean", "object",
                "any", "unknown", "never",
            ],
            Self::Json | Self::Toml | Self::Yaml => &["true", "false", "null"],
            Self::Shell => &["true", "false", "null"],
            Self::C => &[
                "void", "int", "char", "short", "long", "float", "double", "bool", "size_t",
                "true", "false", "NULL", "nullptr",
            ],
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Normal,
    Keyword,
    Type,
    String,
    Comment,
    Number,
    Function,
    Header,
    Attribute,
}

impl TokenKind {
    /// Returns an ANSI SGR foreground color sequence for terminals and WASI hosts.
    pub fn ansi_fg(self) -> &'static str {
        match self {
            Self::Normal => "\x1b[0m",
            Self::Keyword => "\x1b[1;35m",   // bold magenta
            Self::Type => "\x1b[36m",        // cyan
            Self::String => "\x1b[32m",      // green
            Self::Comment => "\x1b[90m",     // dark gray
            Self::Number => "\x1b[33m",      // yellow
            Self::Function => "\x1b[34m",    // blue
            Self::Header => "\x1b[1;36m",    // bold cyan
            Self::Attribute => "\x1b[33m",   // yellow
        }
    }
}

/// Tokenizes a single line into per-character token kinds (matching `line.chars().count()`).
pub fn tokenize_line(lang: Language, line: &str, in_block_comment: &mut bool) -> Vec<TokenKind> {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut kinds = vec![TokenKind::Normal; n];

    if lang == Language::Plain {
        return kinds;
    }

    if lang == Language::Markdown {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            kinds.fill(TokenKind::Header);
            return kinds;
        }
    }

    let line_comment = lang.line_comment();
    let block_comments = lang.has_block_comments();
    let keywords = lang.keywords();
    let types = lang.types_or_literals();

    let mut i = 0;
    while i < n {
        if *in_block_comment {
            kinds[i] = TokenKind::Comment;
            if chars[i] == '*' && i + 1 < n && chars[i + 1] == '/' {
                kinds[i + 1] = TokenKind::Comment;
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        // Line comment
        if let Some(prefix) = line_comment {
            if starts_with_chars(&chars, i, prefix) {
                for slot in &mut kinds[i..n] {
                    *slot = TokenKind::Comment;
                }
                break;
            }
        }

        // Block comment start
        if block_comments && chars[i] == '/' && i + 1 < n && chars[i + 1] == '*' {
            *in_block_comment = true;
            kinds[i] = TokenKind::Comment;
            kinds[i + 1] = TokenKind::Comment;
            i += 2;
            continue;
        }

        // TOML [section] header
        if lang == Language::Toml && i == 0 && chars[0] == '[' {
            for slot in &mut kinds[0..n] {
                *slot = TokenKind::Header;
            }
            break;
        }

        // Rust attribute #[...]
        if lang == Language::Rust && chars[i] == '#' && i + 1 < n && chars[i + 1] == '[' {
            for slot in &mut kinds[i..n] {
                *slot = TokenKind::Attribute;
            }
            break;
        }

        // HTML tags
        if lang == Language::Html && chars[i] == '<' {
            let start = i;
            i += 1;
            while i < n && chars[i] != '>' {
                i += 1;
            }
            if i < n {
                i += 1;
            }
            for slot in &mut kinds[start..i] {
                *slot = TokenKind::Keyword;
            }
            continue;
        }

        // Strings ("..." or '...')
        if chars[i] == '"' || (chars[i] == '\'' && lang != Language::Rust) {
            let quote = chars[i];
            let start = i;
            i += 1;
            while i < n {
                if chars[i] == '\\' && i + 1 < n {
                    i += 2;
                    continue;
                }
                if chars[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            for slot in &mut kinds[start..i] {
                *slot = TokenKind::String;
            }
            continue;
        }

        // Numbers
        if chars[i].is_ascii_digit()
            && (i == 0 || !is_ident_char(chars[i - 1]))
        {
            let start = i;
            i += 1;
            while i < n
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            for slot in &mut kinds[start..i] {
                *slot = TokenKind::Number;
            }
            continue;
        }

        // Identifiers / keywords / types / function calls
        if is_ident_start(chars[i]) {
            let start = i;
            i += 1;
            while i < n && is_ident_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = if keywords.contains(&word.as_str()) {
                TokenKind::Keyword
            } else if types.contains(&word.as_str()) {
                TokenKind::Type
            } else if i < n && chars[i] == '(' {
                TokenKind::Function
            } else if (lang == Language::Json || lang == Language::Yaml)
                && i < n
                && chars[i] == ':'
            {
                TokenKind::Header
            } else {
                TokenKind::Normal
            };
            for slot in &mut kinds[start..i] {
                *slot = kind;
            }
            continue;
        }

        i += 1;
    }

    kinds
}

fn starts_with_chars(chars: &[char], idx: usize, prefix: &str) -> bool {
    let p: Vec<char> = prefix.chars().collect();
    if idx + p.len() > chars.len() {
        return false;
    }
    chars[idx..idx + p.len()] == p[..]
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
}
