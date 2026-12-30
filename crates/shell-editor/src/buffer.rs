/// Maximum number of undo/redo snapshots retained in memory.
const MAX_UNDO_HISTORY: usize = 256;

/// Character-indexed cursor position (UTF-8 safe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Position {
    pub row: usize,
    pub col: usize,
}

/// Match location returned by incremental search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    pub row: usize,
    pub start_col: usize,
    pub end_col: usize,
}

#[derive(Debug, Clone)]
struct EditSnapshot {
    lines: Vec<String>,
    cursor: Position,
    dirty: bool,
}

/// UTF-8 safe line buffer with bounded Undo/Redo history and search.
#[derive(Debug, Clone)]
pub struct TextBuffer {
    lines: Vec<String>,
    pub cursor: Position,
    pub dirty: bool,
    undo_stack: Vec<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl TextBuffer {
    pub fn new_empty() -> Self {
        Self {
            lines: vec![String::new()],
            cursor: Position::default(),
            dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_text(text: &str) -> Self {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut lines: Vec<String> = normalized.split('\n').map(str::to_string).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        Self {
            lines,
            cursor: Position::default(),
            dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn to_text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, row: usize) -> &str {
        self.lines.get(row).map(String::as_str).unwrap_or("")
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn line_len_chars(&self, row: usize) -> usize {
        self.line(row).chars().count()
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(EditSnapshot {
            lines: self.lines.clone(),
            cursor: self.cursor,
            dirty: self.dirty,
        });
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(EditSnapshot {
                lines: self.lines.clone(),
                cursor: self.cursor,
                dirty: self.dirty,
            });
            self.lines = prev.lines;
            self.cursor = prev.cursor;
            self.dirty = prev.dirty;
            self.clamp_cursor();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(EditSnapshot {
                lines: self.lines.clone(),
                cursor: self.cursor,
                dirty: self.dirty,
            });
            self.lines = next.lines;
            self.cursor = next.cursor;
            self.dirty = next.dirty;
            self.clamp_cursor();
            true
        } else {
            false
        }
    }

    pub fn clamp_cursor(&mut self) {
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        if self.cursor.row >= self.lines.len() {
            self.cursor.row = self.lines.len() - 1;
        }
        let max_col = self.line_len_chars(self.cursor.row);
        if self.cursor.col > max_col {
            self.cursor.col = max_col;
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        if ch == '\n' {
            self.insert_newline();
            return;
        }
        self.push_undo();
        let line = &mut self.lines[self.cursor.row];
        let byte_idx = char_to_byte_idx(line, self.cursor.col);
        line.insert(byte_idx, ch);
        self.cursor.col += 1;
        self.dirty = true;
    }

    pub fn insert_str(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.push_undo();
        for ch in s.chars() {
            if ch == '\n' {
                self.insert_newline_no_undo();
            } else {
                let line = &mut self.lines[self.cursor.row];
                let byte_idx = char_to_byte_idx(line, self.cursor.col);
                line.insert(byte_idx, ch);
                self.cursor.col += 1;
            }
        }
        self.dirty = true;
    }

    pub fn insert_newline(&mut self) {
        self.push_undo();
        self.insert_newline_no_undo();
        self.dirty = true;
    }

    fn insert_newline_no_undo(&mut self) {
        let current = &self.lines[self.cursor.row];
        let indent: String = current
            .chars()
            .take(self.cursor.col)
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let byte_idx = char_to_byte_idx(current, self.cursor.col);
        let tail = current[byte_idx..].to_string();
        self.lines[self.cursor.row].truncate(byte_idx);
        let indent_len = indent.chars().count();
        let new_line = format!("{}{}", indent, tail);
        self.cursor.row += 1;
        self.lines.insert(self.cursor.row, new_line);
        self.cursor.col = indent_len;
    }

    pub fn backspace(&mut self) {
        if self.cursor.col > 0 {
            self.push_undo();
            let line = &mut self.lines[self.cursor.row];
            let start = char_to_byte_idx(line, self.cursor.col - 1);
            let end = char_to_byte_idx(line, self.cursor.col);
            line.replace_range(start..end, "");
            self.cursor.col -= 1;
            self.dirty = true;
        } else if self.cursor.row > 0 {
            self.push_undo();
            let tail = self.lines.remove(self.cursor.row);
            self.cursor.row -= 1;
            let new_col = self.line_len_chars(self.cursor.row);
            self.lines[self.cursor.row].push_str(&tail);
            self.cursor.col = new_col;
            self.dirty = true;
        }
    }

    pub fn delete_char(&mut self) {
        let len = self.line_len_chars(self.cursor.row);
        if self.cursor.col < len {
            self.push_undo();
            let line = &mut self.lines[self.cursor.row];
            let start = char_to_byte_idx(line, self.cursor.col);
            let end = char_to_byte_idx(line, self.cursor.col + 1);
            line.replace_range(start..end, "");
            self.dirty = true;
        } else if self.cursor.row + 1 < self.lines.len() {
            self.push_undo();
            let next = self.lines.remove(self.cursor.row + 1);
            self.lines[self.cursor.row].push_str(&next);
            self.dirty = true;
        }
    }

    pub fn move_line_up(&mut self) -> bool {
        if self.cursor.row == 0 {
            return false;
        }
        self.push_undo();
        self.lines.swap(self.cursor.row, self.cursor.row - 1);
        self.cursor.row -= 1;
        self.dirty = true;
        true
    }

    pub fn move_line_down(&mut self) -> bool {
        if self.cursor.row + 1 >= self.lines.len() {
            return false;
        }
        self.push_undo();
        self.lines.swap(self.cursor.row, self.cursor.row + 1);
        self.cursor.row += 1;
        self.dirty = true;
        true
    }

    pub fn toggle_line_comment(&mut self, prefix: &str) {
        self.push_undo();
        let line = &mut self.lines[self.cursor.row];
        let trimmed_start = line.len() - line.trim_start().len();
        let token_space = format!("{} ", prefix);
        if line[trimmed_start..].starts_with(&token_space) {
            line.replace_range(trimmed_start..trimmed_start + token_space.len(), "");
            self.cursor.col = self.cursor.col.saturating_sub(token_space.chars().count());
        } else if line[trimmed_start..].starts_with(prefix) {
            line.replace_range(trimmed_start..trimmed_start + prefix.len(), "");
            self.cursor.col = self.cursor.col.saturating_sub(prefix.chars().count());
        } else {
            line.insert_str(trimmed_start, &token_space);
            self.cursor.col += token_space.chars().count();
        }
        self.clamp_cursor();
        self.dirty = true;
    }

    pub fn backspace_pair(&mut self) -> bool {
        if self.cursor.col == 0 {
            return false;
        }
        let line = &self.lines[self.cursor.row];
        let chars: Vec<char> = line.chars().collect();
        let prev = chars.get(self.cursor.col - 1).copied();
        let next = chars.get(self.cursor.col).copied();
        let is_pair = matches!(
            (prev, next),
            (Some('('), Some(')'))
                | (Some('['), Some(']'))
                | (Some('{'), Some('}'))
                | (Some('"'), Some('"'))
                | (Some('\''), Some('\''))
        );
        if !is_pair {
            return false;
        }
        self.push_undo();
        let start = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col - 1);
        let end = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col + 1);
        self.lines[self.cursor.row].replace_range(start..end, "");
        self.cursor.col -= 1;
        self.dirty = true;
        true
    }

    pub fn duplicate_line(&mut self) {
        self.push_undo();
        let copy = self.lines[self.cursor.row].clone();
        self.cursor.row += 1;
        self.lines.insert(self.cursor.row, copy);
        self.clamp_cursor();
        self.dirty = true;
    }

    pub fn delete_line(&mut self) {
        self.push_undo();
        if self.lines.len() == 1 {
            self.lines[0].clear();
            self.cursor.col = 0;
        } else {
            self.lines.remove(self.cursor.row);
            if self.cursor.row >= self.lines.len() {
                self.cursor.row = self.lines.len() - 1;
            }
            self.clamp_cursor();
        }
        self.dirty = true;
    }

    pub fn move_left(&mut self) {
        if self.cursor.col > 0 {
            self.cursor.col -= 1;
        } else if self.cursor.row > 0 {
            self.cursor.row -= 1;
            self.cursor.col = self.line_len_chars(self.cursor.row);
        }
    }

    pub fn move_right(&mut self) {
        let len = self.line_len_chars(self.cursor.row);
        if self.cursor.col < len {
            self.cursor.col += 1;
        } else if self.cursor.row + 1 < self.lines.len() {
            self.cursor.row += 1;
            self.cursor.col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor.row > 0 {
            self.cursor.row -= 1;
            self.clamp_cursor();
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor.row + 1 < self.lines.len() {
            self.cursor.row += 1;
            self.clamp_cursor();
        }
    }

    pub fn move_home(&mut self) {
        self.cursor.col = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor.col = self.line_len_chars(self.cursor.row);
    }

    pub fn page_up(&mut self, rows: usize) {
        self.cursor.row = self.cursor.row.saturating_sub(rows.max(1));
        self.clamp_cursor();
    }

    pub fn page_down(&mut self, rows: usize) {
        self.cursor.row = (self.cursor.row + rows.max(1)).min(self.lines.len().saturating_sub(1));
        self.clamp_cursor();
    }

    /// Case-insensitive incremental search across all lines (UTF-8 char indices).
    pub fn search_all(&self, query: &str) -> Vec<SearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle: Vec<char> = query.to_lowercase().chars().collect();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        for (row, line) in self.lines.iter().enumerate() {
            let haystack: Vec<char> = line.to_lowercase().chars().collect();
            if haystack.len() < needle.len() {
                continue;
            }
            let mut col = 0;
            while col + needle.len() <= haystack.len() {
                if haystack[col..col + needle.len()] == needle[..] {
                    matches.push(SearchMatch {
                        row,
                        start_col: col,
                        end_col: col + needle.len(),
                    });
                    col += needle.len();
                } else {
                    col += 1;
                }
            }
        }
        matches
    }
}

pub fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}
