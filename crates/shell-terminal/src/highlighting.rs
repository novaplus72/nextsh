use crate::prompt::parse_theme_color;
use nu_ansi_term::{Color, Style};
use reedline::{Highlighter, StyledText};
use shell_config::Theme;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighlightKind {
    CommandBuiltin,
    CommandExternal,
    Keyword,
    Flag,
    Variable,
    StringLit,
    Number,
    Operator,
    Comment,
    Plain,
}

impl HighlightKind {
    pub fn style_with_theme(self, theme: &Theme) -> Style {
        match self {
            HighlightKind::CommandBuiltin => Style::new()
                .fg(parse_theme_color(&theme.builtin_color, Color::Cyan))
                .bold(),
            HighlightKind::CommandExternal => Style::new()
                .fg(parse_theme_color(&theme.ok_color, Color::Green)),
            HighlightKind::Keyword => Style::new()
                .fg(parse_theme_color(&theme.keyword_color, Color::Magenta))
                .bold(),
            HighlightKind::Flag => Style::new().fg(Color::LightCyan),
            HighlightKind::Variable => Style::new()
                .fg(parse_theme_color(&theme.variable_color, Color::LightBlue)),
            HighlightKind::StringLit => Style::new()
                .fg(parse_theme_color(&theme.string_color, Color::Yellow)),
            HighlightKind::Number => Style::new().fg(Color::LightPurple),
            HighlightKind::Operator => Style::new()
                .fg(parse_theme_color(&theme.error_color, Color::LightRed))
                .bold(),
            HighlightKind::Comment => Style::new().fg(Color::DarkGray),
            HighlightKind::Plain => Style::new(),
        }
    }
}

/// Real-time syntax highlighter tailored for nextsh commands and pipelines.
pub struct NextshHighlighter {
    builtins: HashSet<String>,
    theme: Theme,
}

impl NextshHighlighter {
    pub fn new(builtins: impl IntoIterator<Item = String>) -> Self {
        Self::with_theme(builtins, Theme::default())
    }

    pub fn with_theme(builtins: impl IntoIterator<Item = String>, theme: Theme) -> Self {
        Self {
            builtins: builtins.into_iter().collect(),
            theme,
        }
    }

    /// Classifies the input line into contiguous styled segments.
    pub fn classify(&self, line: &str) -> Vec<(String, HighlightKind)> {
        let mut out = Vec::new();
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut expect_command = true;

        while i < bytes.len() {
            let ch = line[i..].chars().next().unwrap();

            if ch.is_whitespace() {
                let start = i;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    if !c.is_whitespace() {
                        break;
                    }
                    if c == '\n' {
                        expect_command = true;
                    }
                    i += c.len_utf8();
                }
                out.push((line[start..i].to_string(), HighlightKind::Plain));
                continue;
            }

            if ch == '#' {
                let start = i;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                out.push((line[start..i].to_string(), HighlightKind::Comment));
                continue;
            }

            if ch == '"' || ch == '\'' {
                let quote = ch;
                let start = i;
                i += 1;
                let mut esc = false;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    i += c.len_utf8();
                    if esc {
                        esc = false;
                        continue;
                    }
                    if quote == '"' && c == '\\' {
                        esc = true;
                        continue;
                    }
                    if c == quote {
                        break;
                    }
                }
                out.push((line[start..i].to_string(), HighlightKind::StringLit));
                expect_command = false;
                continue;
            }

            if matches!(ch, '|' | ';' | '=' | '!' | '<' | '>' | '+' | '*' | '{' | '}' | '(' | ')' | '[' | ']') {
                let start = i;
                i += ch.len_utf8();
                if matches!(ch, '=' | '!' | '<' | '>') && bytes.get(i) == Some(&b'=') {
                    i += 1;
                }
                if matches!(ch, '|' | ';' | '{') {
                    expect_command = true;
                }
                out.push((line[start..i].to_string(), HighlightKind::Operator));
                continue;
            }

            if ch == '$' {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    if c.is_alphanumeric() || c == '_' || c == '.' {
                        i += c.len_utf8();
                    } else {
                        break;
                    }
                }
                out.push((line[start..i].to_string(), HighlightKind::Variable));
                expect_command = false;
                continue;
            }

            let start = i;
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap();
                if c.is_whitespace()
                    || matches!(c, '|' | ';' | '=' | '!' | '<' | '>' | '+' | '*' | '{' | '}' | '(' | ')' | '[' | ']' | '"' | '\'')
                {
                    break;
                }
                i += c.len_utf8();
            }
            let word = &line[start..i];
            let kind = if matches!(word, "let" | "mut" | "def" | "alias" | "for" | "in" | "while" | "if" | "else" | "true" | "false" | "null") {
                expect_command = false;
                HighlightKind::Keyword
            } else if expect_command {
                expect_command = false;
                if self.builtins.contains(word) {
                    HighlightKind::CommandBuiltin
                } else {
                    HighlightKind::CommandExternal
                }
            } else if word.starts_with('-') && word.len() > 1 {
                HighlightKind::Flag
            } else if word.parse::<f64>().is_ok() {
                HighlightKind::Number
            } else {
                HighlightKind::Plain
            };
            out.push((word.to_string(), kind));
        }

        out
    }
}

impl Highlighter for NextshHighlighter {
    fn highlight(&self, line: &str, _cursor: usize) -> StyledText {
        let mut styled = StyledText::new();
        for (segment, kind) in self.classify(line) {
            styled.push((kind.style_with_theme(&self.theme), segment));
        }
        styled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_new_keywords_and_builtins() {
        let hl = NextshHighlighter::new(["echo", "lines", "length"].into_iter().map(String::from));
        let tokens = hl.classify("for x in $items { echo $x }");
        assert!(tokens.contains(&("for".to_string(), HighlightKind::Keyword)));
        assert!(tokens.contains(&("in".to_string(), HighlightKind::Keyword)));
        assert!(tokens.contains(&("$items".to_string(), HighlightKind::Variable)));
        assert!(tokens.contains(&("echo".to_string(), HighlightKind::CommandBuiltin)));
    }
}
