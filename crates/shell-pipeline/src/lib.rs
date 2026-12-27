use std::collections::BTreeMap;
use std::fmt;

/// Byte range in the source input used for structured error reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

/// Structured error produced by the lexer, parser, evaluator, or commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellError {
    pub code: &'static str,
    pub message: String,
    pub span: Option<Span>,
    pub help: Option<String>,
}

impl ShellError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            span: None,
            help: None,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Formats the error with optional line/column context from the source string.
    pub fn render(&self, source: Option<&str>) -> String {
        let mut out = format!("\x1b[1;31m✖ [{}]\x1b[0m {}", self.code, self.message);
        if let (Some(span), Some(src)) = (self.span, source) {
            let (line, col) = byte_offset_to_line_col(src, span.start);
            out.push_str(&format!("\n  \x1b[90m╭─\x1b[0m satır {}, sütun {}", line, col));
            if let Some(src_line) = src.lines().nth(line - 1) {
                out.push_str(&format!("\n  \x1b[90m│\x1b[0m {}", src_line));
                let caret_pad = " ".repeat(col.saturating_sub(1));
                let caret_len = span
                    .end
                    .saturating_sub(span.start)
                    .max(1)
                    .min(src_line.len().saturating_sub(col - 1).max(1));
                out.push_str(&format!("\n  \x1b[90m│\x1b[0m \x1b[31m{}{}\x1b[0m", caret_pad, "^".repeat(caret_len)));
            }
        }
        if let Some(help) = &self.help {
            out.push_str(&format!("\n  \x1b[36mℹ ipucu:\x1b[0m {}", help));
        }
        out
    }
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.render(None))
    }
}

impl std::error::Error for ShellError {}

fn byte_offset_to_line_col(src: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(src.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Core typed value model inspired by structured data shells.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nothing,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    List(Vec<Value>),
    Record(BTreeMap<String, Value>),
    Binary(Vec<u8>),
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nothing => "nothing",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::String(_) => "string",
            Value::List(_) => "list",
            Value::Record(_) => "record",
            Value::Binary(_) => "binary",
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Nothing => false,
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Float(f) => *f != 0.0,
            Value::String(s) => !s.is_empty(),
            Value::List(items) => !items.is_empty(),
            Value::Record(map) => !map.is_empty(),
            Value::Binary(bytes) => !bytes.is_empty(),
        }
    }

    pub fn to_plain_string(&self) -> String {
        match self {
            Value::Nothing => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Int(n) => n.to_string(),
            Value::Float(f) => f.to_string(),
            Value::String(s) => s.clone(),
            Value::List(items) => {
                let parts: Vec<String> = items.iter().map(Value::to_plain_string).collect();
                parts.join("\n")
            }
            Value::Record(map) => {
                let parts: Vec<String> = map
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v.to_plain_string()))
                    .collect();
                format!("{{ {} }}", parts.join(", "))
            }
            Value::Binary(bytes) => format!("<binary {} bytes>", bytes.len()),
        }
    }

    /// Renders a value for modern terminal display with rounded Unicode tables.
    pub fn render_terminal(&self) -> String {
        match self {
            Value::List(items) if !items.is_empty() && items.iter().all(|v| matches!(v, Value::Record(_))) => {
                render_records_table(items)
            }
            Value::Record(map) => {
                if map.is_empty() {
                    return "{}".to_string();
                }
                let max_key = map.keys().map(|k| k.chars().count()).max().unwrap_or(0);
                let mut lines = Vec::with_capacity(map.len());
                for (k, v) in map {
                    lines.push(format!(
                        "\x1b[1;36m{:width$}\x1b[0m \x1b[90m│\x1b[0m {}",
                        k,
                        v.to_plain_string(),
                        width = max_key
                    ));
                }
                lines.join("\n")
            }
            _ => self.to_plain_string(),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Value::Binary(b) => b,
            other => {
                let s = other.to_plain_string();
                if s.is_empty() {
                    Vec::new()
                } else {
                    format!("{}\n", s).into_bytes()
                }
            }
        }
    }
}

fn render_records_table(items: &[Value]) -> String {
    let mut columns: Vec<String> = Vec::new();
    for item in items {
        if let Value::Record(map) = item {
            for key in map.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }

    let mut widths: Vec<usize> = columns.iter().map(|c| c.chars().count()).collect();
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(items.len());
    for item in items {
        if let Value::Record(map) = item {
            let row: Vec<String> = columns
                .iter()
                .enumerate()
                .map(|(i, col)| {
                    let cell = map.get(col).map(Value::to_plain_string).unwrap_or_default();
                    let w = cell.chars().count();
                    if w > widths[i] {
                        widths[i] = w;
                    }
                    cell
                })
                .collect();
            rows.push(row);
        }
    }

    let border = |left: &str, mid: &str, right: &str| -> String {
        let mut s = String::from(left);
        for (i, w) in widths.iter().enumerate() {
            if i > 0 {
                s.push_str(mid);
            }
            s.push_str(&"─".repeat(*w + 2));
        }
        s.push_str(right);
        format!("\x1b[90m{}\x1b[0m", s)
    };

    let format_row = |cells: &[String], header: bool| -> String {
        let mut line = String::from("\x1b[90m│\x1b[0m ");
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                line.push_str(" \x1b[90m│\x1b[0m ");
            }
            let pad = " ".repeat(widths[i].saturating_sub(cell.chars().count()));
            if header {
                line.push_str(&format!("\x1b[1;36m{}\x1b[0m{}", cell, pad));
            } else {
                line.push_str(&format!("{}{}", cell, pad));
            }
        }
        line.push_str(" \x1b[90m│\x1b[0m");
        line
    };

    let mut out = Vec::with_capacity(rows.len() + 4);
    out.push(border("╭", "┬", "╮"));
    out.push(format_row(&columns, true));
    out.push(border("├", "┼", "┤"));
    for row in &rows {
        out.push(format_row(row, false));
    }
    out.push(border("╰", "┴", "╯"));
    out.join("\n")
}

/// Dual-channel pipeline data: structured `Value` or raw `ByteStream` for Unix compatibility.
#[derive(Debug, Clone, PartialEq)]
pub enum PipelineData {
    Empty,
    Value(Value),
    ByteStream(Vec<u8>),
}

impl PipelineData {
    pub fn into_value(self) -> Value {
        match self {
            PipelineData::Empty => Value::Nothing,
            PipelineData::Value(v) => v,
            PipelineData::ByteStream(bytes) => match String::from_utf8(bytes) {
                Ok(s) => Value::String(s.trim_end_matches(['\r', '\n']).to_string()),
                Err(e) => Value::Binary(e.into_bytes()),
            },
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            PipelineData::Empty => Vec::new(),
            PipelineData::Value(v) => v.into_bytes(),
            PipelineData::ByteStream(bytes) => bytes,
        }
    }

    pub fn render_terminal(&self) -> String {
        match self {
            PipelineData::Empty => String::new(),
            PipelineData::Value(v) => v.render_terminal(),
            PipelineData::ByteStream(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            PipelineData::Empty => true,
            PipelineData::Value(Value::Nothing) => true,
            PipelineData::ByteStream(b) => b.is_empty(),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_record_list_as_rounded_table() {
        let mut r1 = BTreeMap::new();
        r1.insert("name".to_string(), Value::String("Ali".to_string()));
        r1.insert("age".to_string(), Value::Int(24));

        let mut r2 = BTreeMap::new();
        r2.insert("name".to_string(), Value::String("Ayse".to_string()));
        r2.insert("age".to_string(), Value::Int(19));

        let table = Value::List(vec![Value::Record(r1), Value::Record(r2)]).render_terminal();
        assert!(table.contains("╭"));
        assert!(table.contains("age"));
        assert!(table.contains("Ali"));
        assert!(table.contains("╰"));
    }

    #[test]
    fn error_render_includes_line_col_and_help() {
        let src = "let x = 1\nfoo |";
        let err = ShellError::new("PARSE", "Beklenmeyen boru sonu")
            .with_span(Span::new(14, 15))
            .with_help("Boru operatöründen sonra bir komut yazın.");
        let rendered = err.render(Some(src));
        assert!(rendered.contains("satır 2, sütun 5"));
        assert!(rendered.contains("ipucu:"));
    }
}
