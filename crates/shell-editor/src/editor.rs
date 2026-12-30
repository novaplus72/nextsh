use crate::buffer::{Position, SearchMatch, TextBuffer};
use crate::highlight::{tokenize_line, Language, TokenKind};
use crate::io::FileStore;
use std::path::{Path, PathBuf};

/// Platform-independent key input event (shared by native terminals and WASI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorKey {
    Char(char),
    Enter,
    Backspace,
    Delete,
    Tab,
    Esc,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Ctrl(char),
    F(u8),
    ScrollUp,
    ScrollDown,
    AltUp,
    AltDown,
    AltLeft,
    AltRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Normal,
    Search,
    OpenPrompt,
    SaveAsPrompt,
    ConfirmQuit,
    GotoLinePrompt,
    ReplaceSearchPrompt,
    ReplaceWithPrompt,
    QuickOpenPrompt,
}

/// Snapshot of an inactive open buffer/tab.
#[derive(Debug, Clone)]
pub struct OpenTab {
    pub buffer: TextBuffer,
    pub path: Option<PathBuf>,
    pub language: Language,
    pub row_offset: usize,
    pub col_offset: usize,
}

/// Rendered terminal frame containing ANSI lines and 0-based screen cursor coords.
#[derive(Debug, Clone)]
pub struct RenderedFrame {
    pub lines: Vec<String>,
    pub cursor_row: u16,
    pub cursor_col: u16,
}

/// Core micro-inspired terminal editor state machine (100% platform-agnostic).
pub struct Editor {
    pub buffer: TextBuffer,
    pub path: Option<PathBuf>,
    pub language: Language,
    pub mode: EditorMode,
    pub status: String,
    pub row_offset: usize,
    pub col_offset: usize,
    pub search_query: String,
    pub search_matches: Vec<SearchMatch>,
    pub active_match: Option<usize>,
    search_origin: Position,
    prompt_input: String,
    replace_from: String,
    clipboard: String,
    pub theme_name: String,
    tab_width: usize,
    tabs: Vec<OpenTab>,
    active_tab: usize,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    pub fn new() -> Self {
        Self {
            buffer: TextBuffer::new_empty(),
            path: None,
            language: Language::Plain,
            mode: EditorMode::Normal,
            status: "Ctrl+S kaydet · Ctrl+F ara · Ctrl+O aç · Ctrl+Q çık".to_string(),
            row_offset: 0,
            col_offset: 0,
            search_query: String::new(),
            search_matches: Vec::new(),
            active_match: None,
            search_origin: Position::default(),
            prompt_input: String::new(),
            replace_from: String::new(),
            clipboard: String::new(),
            theme_name: "default".to_string(),
            tab_width: 4,
            tabs: vec![OpenTab {
                buffer: TextBuffer::new_empty(),
                path: None,
                language: Language::Plain,
                row_offset: 0,
                col_offset: 0,
            }],
            active_tab: 0,
        }
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    fn save_active_tab(&mut self) {
        if let Some(slot) = self.tabs.get_mut(self.active_tab) {
            slot.buffer = self.buffer.clone();
            slot.path = self.path.clone();
            slot.language = self.language;
            slot.row_offset = self.row_offset;
            slot.col_offset = self.col_offset;
        }
    }

    fn load_active_tab(&mut self) {
        if let Some(slot) = self.tabs.get(self.active_tab).cloned() {
            self.buffer = slot.buffer;
            self.path = slot.path;
            self.language = slot.language;
            self.row_offset = slot.row_offset;
            self.col_offset = slot.col_offset;
            self.clear_search();
        }
    }

    pub fn new_tab(&mut self) {
        self.save_active_tab();
        self.tabs.push(OpenTab {
            buffer: TextBuffer::new_empty(),
            path: None,
            language: Language::Plain,
            row_offset: 0,
            col_offset: 0,
        });
        self.active_tab = self.tabs.len() - 1;
        self.load_active_tab();
        self.status = format!("Yeni sekme ({}/{})", self.active_tab + 1, self.tabs.len());
    }

    pub fn switch_tab(&mut self, forward: bool) {
        if self.tabs.len() <= 1 {
            return;
        }
        self.save_active_tab();
        if forward {
            self.active_tab = (self.active_tab + 1) % self.tabs.len();
        } else {
            self.active_tab = (self.active_tab + self.tabs.len() - 1) % self.tabs.len();
        }
        self.load_active_tab();
        self.status = format!("Sekme {}/{}", self.active_tab + 1, self.tabs.len());
    }

    pub fn close_active_tab(&mut self) -> bool {
        if self.buffer.dirty {
            self.status = "Bu sekmede kaydedilmemiş değişiklik var (önce Ctrl+S veya Ctrl+Q)".to_string();
            return false;
        }
        if self.tabs.len() <= 1 {
            self.buffer = TextBuffer::new_empty();
            self.path = None;
            self.language = Language::Plain;
            self.row_offset = 0;
            self.col_offset = 0;
            self.save_active_tab();
            self.status = "Tampon temizlendi".to_string();
            return true;
        }
        self.tabs.remove(self.active_tab);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.load_active_tab();
        self.status = format!("Sekme kapatıldı ({}/{})", self.active_tab + 1, self.tabs.len());
        true
    }

    pub fn open_with_store<S: FileStore>(&mut self, store: &S, path: &Path) {
        match store.read_to_string(path) {
            Ok(content) => {
                self.buffer = TextBuffer::from_text(&content);
                self.path = Some(path.to_path_buf());
                self.language = Language::from_path(self.path.as_deref());
                self.row_offset = 0;
                self.col_offset = 0;
                self.clear_search();
                self.status = format!("Açıldı: {}", path.display());
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.buffer = TextBuffer::new_empty();
                self.path = Some(path.to_path_buf());
                self.language = Language::from_path(self.path.as_deref());
                self.row_offset = 0;
                self.col_offset = 0;
                self.clear_search();
                self.status = format!("Yeni dosya: {}", path.display());
            }
            Err(err) => {
                self.status = format!("Açma hatası: {}", err);
            }
        }
    }

    pub fn save_with_store<S: FileStore>(&mut self, store: &mut S, target: Option<&Path>) -> bool {
        let Some(path) = target.map(Path::to_path_buf).or_else(|| self.path.clone()) else {
            self.mode = EditorMode::SaveAsPrompt;
            self.prompt_input.clear();
            self.status = "Kaydetme yolu girin:".to_string();
            return false;
        };
        let text = self.buffer.to_text();
        match store.write_string(&path, &text) {
            Ok(()) => {
                self.path = Some(path.clone());
                self.language = Language::from_path(self.path.as_deref());
                self.buffer.mark_saved();
                self.status = format!("Kaydedildi: {} ({} bayt)", path.display(), text.len());
                true
            }
            Err(err) => {
                self.status = format!("Kaydetme hatası: {}", err);
                false
            }
        }
    }

    /// Processes one key event. Returns `true` when the editor should exit.
    pub fn handle_key<S: FileStore>(
        &mut self,
        store: &mut S,
        key: EditorKey,
        viewport_rows: usize,
        viewport_cols: usize,
    ) -> bool {
        let text_rows = viewport_rows.saturating_sub(2).max(1);
        let should_quit = match self.mode {
            EditorMode::Normal => self.handle_normal_key(store, key, text_rows),
            EditorMode::Search => {
                self.handle_search_key(key);
                false
            }
            EditorMode::OpenPrompt => {
                self.handle_open_prompt_key(store, key);
                false
            }
            EditorMode::SaveAsPrompt => {
                self.handle_save_prompt_key(store, key);
                false
            }
            EditorMode::ConfirmQuit => self.handle_confirm_quit_key(store, key),
            EditorMode::GotoLinePrompt => {
                self.handle_goto_line_key(key);
                false
            }
            EditorMode::ReplaceSearchPrompt => {
                self.handle_replace_search_key(key);
                false
            }
            EditorMode::ReplaceWithPrompt => {
                self.handle_replace_with_key(key);
                false
            }
            EditorMode::QuickOpenPrompt => {
                self.handle_quick_open_key(store, key);
                false
            }
        };
        self.ensure_cursor_visible(viewport_rows, viewport_cols);
        should_quit
    }

    fn handle_normal_key<S: FileStore>(
        &mut self,
        store: &mut S,
        key: EditorKey,
        text_rows: usize,
    ) -> bool {
        match key {
            EditorKey::Ctrl('q') => {
                if self.buffer.dirty {
                    self.mode = EditorMode::ConfirmQuit;
                    self.status =
                        "Kaydedilmemiş değişiklikler var! (y) Çık · (s) Kaydet ve çık · (Esc) İptal"
                            .to_string();
                    false
                } else {
                    true
                }
            }
            EditorKey::Ctrl('s') => {
                self.save_with_store(store, None);
                false
            }
            EditorKey::Ctrl('o') => {
                self.mode = EditorMode::OpenPrompt;
                self.prompt_input.clear();
                self.status = "Açılacak dosya yolu:".to_string();
                false
            }
            EditorKey::Ctrl('f') => {
                self.mode = EditorMode::Search;
                self.search_origin = self.buffer.cursor;
                self.search_query.clear();
                self.search_matches.clear();
                self.active_match = None;
                self.status = "Arama (yazmaya başlayın · Enter sonraki · Esc iptal)".to_string();
                false
            }
            EditorKey::Ctrl('n') | EditorKey::F(3) => {
                self.jump_match(true);
                false
            }
            EditorKey::Ctrl('t') => {
                self.new_tab();
                false
            }
            EditorKey::Ctrl('w') => {
                self.close_active_tab();
                false
            }
            EditorKey::AltRight => {
                self.switch_tab(true);
                false
            }
            EditorKey::AltLeft => {
                self.switch_tab(false);
                false
            }
            EditorKey::Ctrl('p') => {
                self.mode = EditorMode::QuickOpenPrompt;
                self.prompt_input.clear();
                self.status = "Hızlı aç (dosya adı parçası · Enter aç · Esc iptal)".to_string();
                false
            }
            EditorKey::Ctrl('z') => {
                if self.buffer.undo() {
                    self.status = "Geri alındı (Undo)".to_string();
                    self.refresh_search_matches(false);
                } else {
                    self.status = "Geri alınacak işlem yok".to_string();
                }
                false
            }
            EditorKey::Ctrl('y') => {
                if self.buffer.redo() {
                    self.status = "Yinelendi (Redo)".to_string();
                    self.refresh_search_matches(false);
                } else {
                    self.status = "Yinelenecek işlem yok".to_string();
                }
                false
            }
            EditorKey::Ctrl('d') => {
                self.buffer.duplicate_line();
                self.status = "Satır çoğaltıldı".to_string();
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Ctrl('g') => {
                self.mode = EditorMode::GotoLinePrompt;
                self.prompt_input.clear();
                self.status = format!("Satır numarası (1-{}):", self.buffer.line_count());
                false
            }
            EditorKey::Ctrl('i') => {
                let text = self.buffer.to_text();
                let words = text.split_whitespace().count();
                let chars = text.chars().count();
                self.status = format!(
                    "{} satır · {} kelime · {} karakter · {} bayt",
                    self.buffer.line_count(),
                    words,
                    chars,
                    text.len()
                );
                false
            }
            EditorKey::Ctrl('c') => {
                self.clipboard = self.buffer.line(self.buffer.cursor.row).to_string();
                self.status = format!("Satır kopyalandı ({} karakter)", self.clipboard.chars().count());
                false
            }
            EditorKey::Ctrl('x') => {
                self.clipboard = self.buffer.line(self.buffer.cursor.row).to_string();
                self.buffer.delete_line();
                self.status = "Satır kesildi".to_string();
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Ctrl('v') => {
                if !self.clipboard.is_empty() {
                    let clip = self.clipboard.clone();
                    self.buffer.insert_str(&clip);
                    self.status = "Yapıştırıldı".to_string();
                    self.refresh_search_matches(false);
                } else {
                    self.status = "Pano boş".to_string();
                }
                false
            }
            EditorKey::Ctrl('h') => {
                self.mode = EditorMode::ReplaceSearchPrompt;
                self.prompt_input.clear();
                self.replace_from.clear();
                self.status = "Değiştirilecek metni girin:".to_string();
                false
            }
            EditorKey::Ctrl('k') => {
                self.buffer.delete_line();
                self.status = "Satır silindi".to_string();
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Char(ch) => {
                let closing = match ch {
                    '(' => Some(')'),
                    '[' => Some(']'),
                    '{' => Some('}'),
                    '"' => Some('"'),
                    '\'' => Some('\''),
                    _ => None,
                };
                let next_char = self
                    .buffer
                    .line(self.buffer.cursor.row)
                    .chars()
                    .nth(self.buffer.cursor.col);
                if matches!(ch, ')' | ']' | '}' | '"' | '\'') && next_char == Some(ch) {
                    self.buffer.move_right();
                } else if let Some(close) = closing {
                    self.buffer.insert_char(ch);
                    self.buffer.insert_char(close);
                    self.buffer.move_left();
                } else {
                    self.buffer.insert_char(ch);
                }
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Tab => {
                let spaces = " ".repeat(self.tab_width);
                self.buffer.insert_str(&spaces);
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Enter => {
                self.buffer.insert_newline();
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Backspace => {
                if !self.buffer.backspace_pair() {
                    self.buffer.backspace();
                }
                self.refresh_search_matches(false);
                false
            }
            EditorKey::AltUp => {
                if self.buffer.move_line_up() {
                    self.status = "Satır yukarı taşındı".to_string();
                }
                false
            }
            EditorKey::AltDown => {
                if self.buffer.move_line_down() {
                    self.status = "Satır aşağı taşındı".to_string();
                }
                false
            }
            EditorKey::Ctrl('/') => {
                if let Some(prefix) = self.language.line_comment() {
                    self.buffer.toggle_line_comment(prefix);
                    self.status = format!("Yorum satırı değiştirildi (`{}`)", prefix);
                } else {
                    self.status = "Bu dil için tek satır yorum öneki tanımlı değil".to_string();
                }
                false
            }
            EditorKey::Delete => {
                self.buffer.delete_char();
                self.refresh_search_matches(false);
                false
            }
            EditorKey::Left => {
                self.buffer.move_left();
                false
            }
            EditorKey::Right => {
                self.buffer.move_right();
                false
            }
            EditorKey::Up => {
                self.buffer.move_up();
                false
            }
            EditorKey::Down => {
                self.buffer.move_down();
                false
            }
            EditorKey::Home => {
                self.buffer.move_home();
                false
            }
            EditorKey::End => {
                self.buffer.move_end();
                false
            }
            EditorKey::PageUp => {
                self.buffer.page_up(text_rows);
                false
            }
            EditorKey::PageDown => {
                self.buffer.page_down(text_rows);
                false
            }
            EditorKey::ScrollUp => {
                self.row_offset = self.row_offset.saturating_sub(3);
                if self.buffer.cursor.row >= self.row_offset + text_rows {
                    self.buffer.cursor.row = self.row_offset + text_rows - 1;
                    self.buffer.clamp_cursor();
                }
                false
            }
            EditorKey::ScrollDown => {
                let max_offset = self.buffer.line_count().saturating_sub(1);
                self.row_offset = (self.row_offset + 3).min(max_offset);
                if self.buffer.cursor.row < self.row_offset {
                    self.buffer.cursor.row = self.row_offset;
                    self.buffer.clamp_cursor();
                }
                false
            }
            EditorKey::Esc => {
                self.clear_search();
                self.status = "Ctrl+S kaydet · Ctrl+F ara · Ctrl+O aç · Ctrl+Q çık".to_string();
                false
            }
            _ => false,
        }
    }

    fn handle_search_key(&mut self, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.buffer.cursor = self.search_origin;
                self.buffer.clamp_cursor();
                self.mode = EditorMode::Normal;
                self.clear_search();
                self.status = "Arama iptal edildi".to_string();
            }
            EditorKey::Enter | EditorKey::Ctrl('n') | EditorKey::F(3) => {
                self.jump_match(true);
            }
            EditorKey::Ctrl('p') => {
                self.jump_match(false);
            }
            EditorKey::Backspace => {
                self.search_query.pop();
                self.refresh_search_matches(true);
            }
            EditorKey::Char(ch) => {
                self.search_query.push(ch);
                self.refresh_search_matches(true);
            }
            _ => {}
        }
    }

    fn handle_open_prompt_key<S: FileStore>(&mut self, store: &S, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                self.status = "Dosya açma iptal edildi".to_string();
            }
            EditorKey::Enter => {
                let raw = self.prompt_input.trim().to_string();
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                if !raw.is_empty() {
                    self.open_with_store(store, Path::new(&raw));
                }
            }
            EditorKey::Backspace => {
                self.prompt_input.pop();
            }
            EditorKey::Char(ch) => {
                self.prompt_input.push(ch);
            }
            _ => {}
        }
    }

    fn handle_save_prompt_key<S: FileStore>(&mut self, store: &mut S, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                self.status = "Kaydetme iptal edildi".to_string();
            }
            EditorKey::Enter => {
                let raw = self.prompt_input.trim().to_string();
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                if !raw.is_empty() {
                    self.save_with_store(store, Some(Path::new(&raw)));
                }
            }
            EditorKey::Backspace => {
                self.prompt_input.pop();
            }
            EditorKey::Char(ch) => {
                self.prompt_input.push(ch);
            }
            _ => {}
        }
    }

    fn handle_goto_line_key(&mut self, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                self.status = "Satıra gitme iptal edildi".to_string();
            }
            EditorKey::Enter => {
                let raw = self.prompt_input.trim().to_string();
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                if let Ok(line_num) = raw.parse::<usize>() {
                    let target = line_num
                        .saturating_sub(1)
                        .min(self.buffer.line_count().saturating_sub(1));
                    self.buffer.cursor = Position { row: target, col: 0 };
                    self.status = format!("{}. satıra gidildi", target + 1);
                } else {
                    self.status = "Geçersiz satır numarası".to_string();
                }
            }
            EditorKey::Backspace => {
                self.prompt_input.pop();
            }
            EditorKey::Char(ch) if ch.is_ascii_digit() => {
                self.prompt_input.push(ch);
            }
            _ => {}
        }
    }

    fn handle_replace_search_key(&mut self, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                self.status = "Bul ve değiştir iptal edildi".to_string();
            }
            EditorKey::Enter => {
                if self.prompt_input.is_empty() {
                    self.mode = EditorMode::Normal;
                    self.status = "Aranacak metin boş olamaz".to_string();
                } else {
                    self.replace_from = std::mem::take(&mut self.prompt_input);
                    self.mode = EditorMode::ReplaceWithPrompt;
                    self.status = format!("`{}` ne ile değiştirilsin?:", self.replace_from);
                }
            }
            EditorKey::Backspace => {
                self.prompt_input.pop();
            }
            EditorKey::Char(ch) => {
                self.prompt_input.push(ch);
            }
            _ => {}
        }
    }

    fn handle_quick_open_key<S: FileStore>(&mut self, store: &S, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                self.status = "Hızlı açma iptal edildi".to_string();
            }
            EditorKey::Enter => {
                let query = self.prompt_input.trim().to_ascii_lowercase();
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                if query.is_empty() {
                    return;
                }
                if let Some(found) = find_first_matching_file(Path::new("."), &query, 0) {
                    self.new_tab();
                    self.open_with_store(store, &found);
                } else {
                    self.status = format!("Eşleşen dosya bulunamadı: `{}`", query);
                }
            }
            EditorKey::Backspace => {
                self.prompt_input.pop();
            }
            EditorKey::Char(ch) => {
                self.prompt_input.push(ch);
            }
            _ => {}
        }
    }

    fn handle_replace_with_key(&mut self, key: EditorKey) {
        match key {
            EditorKey::Esc => {
                self.mode = EditorMode::Normal;
                self.prompt_input.clear();
                self.replace_from.clear();
                self.status = "Bul ve değiştir iptal edildi".to_string();
            }
            EditorKey::Enter => {
                let target = std::mem::take(&mut self.replace_from);
                let replacement = std::mem::take(&mut self.prompt_input);
                self.mode = EditorMode::Normal;
                let text = self.buffer.to_text();
                let count = text.matches(&target).count();
                if count > 0 {
                    let updated = text.replace(&target, &replacement);
                    self.buffer = TextBuffer::from_text(&updated);
                    self.buffer.dirty = true;
                    self.status = format!("{} eşleşme değiştirildi", count);
                } else {
                    self.status = format!("`{}` bulunamadı", target);
                }
                self.refresh_search_matches(false);
            }
            EditorKey::Backspace => {
                self.prompt_input.pop();
            }
            EditorKey::Char(ch) => {
                self.prompt_input.push(ch);
            }
            _ => {}
        }
    }

    fn handle_confirm_quit_key<S: FileStore>(&mut self, store: &mut S, key: EditorKey) -> bool {
        match key {
            EditorKey::Char('y') | EditorKey::Char('Y') | EditorKey::Ctrl('q') => true,
            EditorKey::Char('s') | EditorKey::Char('S') => {
                let saved = self.save_with_store(store, None);
                saved
            }
            EditorKey::Esc | EditorKey::Char('n') | EditorKey::Char('N') => {
                self.mode = EditorMode::Normal;
                self.status = "Çıkış iptal edildi".to_string();
                false
            }
            _ => false,
        }
    }

    fn clear_search(&mut self) {
        self.search_query.clear();
        self.search_matches.clear();
        self.active_match = None;
    }

    fn refresh_search_matches(&mut self, jump: bool) {
        self.search_matches = self.buffer.search_all(&self.search_query);
        if self.search_matches.is_empty() {
            self.active_match = None;
            if !self.search_query.is_empty() {
                self.status = format!("Eşleşme bulunamadı: \"{}\"", self.search_query);
            }
            return;
        }
        if jump {
            let origin = self.buffer.cursor;
            let idx = self
                .search_matches
                .iter()
                .position(|m| (m.row, m.start_col) >= (origin.row, origin.col))
                .unwrap_or(0);
            self.active_match = Some(idx);
            let m = self.search_matches[idx];
            self.buffer.cursor = Position {
                row: m.row,
                col: m.start_col,
            };
            self.status = format!(
                "Eşleşme {}/{} — \"{}\"",
                idx + 1,
                self.search_matches.len(),
                self.search_query
            );
        } else if let Some(idx) = self.active_match {
            if idx >= self.search_matches.len() {
                self.active_match = Some(0);
            }
        }
    }

    fn jump_match(&mut self, forward: bool) {
        if self.search_matches.is_empty() {
            if !self.search_query.is_empty() {
                self.refresh_search_matches(true);
            }
            return;
        }
        let len = self.search_matches.len();
        let next = match (self.active_match, forward) {
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
            (None, true) => 0,
            (None, false) => len - 1,
        };
        self.active_match = Some(next);
        let m = self.search_matches[next];
        self.buffer.cursor = Position {
            row: m.row,
            col: m.start_col,
        };
        self.status = format!("Eşleşme {}/{} — \"{}\"", next + 1, len, self.search_query);
    }

    pub fn gutter_width(&self) -> usize {
        let digits = self.buffer.line_count().max(1).to_string().len().max(3);
        digits + 2 // "<digits> │" -> digits + space + bar (+ trailing space rendered)
    }

    pub fn ensure_cursor_visible(&mut self, viewport_rows: usize, viewport_cols: usize) {
        let text_rows = viewport_rows.saturating_sub(2).max(1);
        let gutter = self.gutter_width() + 1;
        let text_cols = viewport_cols.saturating_sub(gutter).max(1);

        if self.buffer.cursor.row < self.row_offset {
            self.row_offset = self.buffer.cursor.row;
        } else if self.buffer.cursor.row >= self.row_offset + text_rows {
            self.row_offset = self.buffer.cursor.row - text_rows + 1;
        }

        if self.buffer.cursor.col < self.col_offset {
            self.col_offset = self.buffer.cursor.col;
        } else if self.buffer.cursor.col >= self.col_offset + text_cols {
            self.col_offset = self.buffer.cursor.col - text_cols + 1;
        }
    }

    /// Renders the editor viewport as ANSI-colored lines (identical across OS & WASI).
    pub fn render_ansi(&self, viewport_rows: usize, viewport_cols: usize) -> RenderedFrame {
        let text_rows = viewport_rows.saturating_sub(2).max(1);
        let num_width = self.buffer.line_count().max(1).to_string().len().max(3);
        let gutter_total = num_width + 3; // "{num} │ "
        let text_cols = viewport_cols.saturating_sub(gutter_total).max(1);

        let mut in_block_comment = false;
        let mut line_comment_states = Vec::with_capacity(self.row_offset + text_rows);
        let scan_end = (self.row_offset + text_rows).min(self.buffer.line_count());
        for row in 0..scan_end {
            let line = self.buffer.line(row);
            let before = in_block_comment;
            let _ = tokenize_line(self.language, line, &mut in_block_comment);
            line_comment_states.push(before);
        }

        let mut out_lines = Vec::with_capacity(viewport_rows.max(2));
        for screen_row in 0..text_rows {
            let file_row = self.row_offset + screen_row;
            if file_row >= self.buffer.line_count() {
                let pad = " ".repeat(num_width);
                out_lines.push(format!("\x1b[90m{} │ ~\x1b[0m\x1b[K", pad));
                continue;
            }

            let is_cursor_line = file_row == self.buffer.cursor.row;
            let gutter_color = if is_cursor_line {
                "\x1b[1;33m"
            } else {
                "\x1b[90m"
            };
            let mut rendered = format!(
                "{}{:>width$} │\x1b[0m ",
                gutter_color,
                file_row + 1,
                width = num_width
            );

            let line = self.buffer.line(file_row);
            let mut comment_state = *line_comment_states.get(file_row).unwrap_or(&false);
            let tokens = tokenize_line(self.language, line, &mut comment_state);
            let chars: Vec<char> = line.chars().collect();

            let start = self.col_offset.min(chars.len());
            let end = (self.col_offset + text_cols).min(chars.len());

            let mut prev_style: Option<&'static str> = None;
            for (col, ch) in chars.iter().enumerate().take(end).skip(start) {
                let style = self.style_for_cell(file_row, col, tokens.get(col).copied().unwrap_or(TokenKind::Normal));
                if prev_style != Some(style) {
                    rendered.push_str("\x1b[0m");
                    rendered.push_str(style);
                    prev_style = Some(style);
                }
                rendered.push(*ch);
            }
            rendered.push_str("\x1b[0m\x1b[K");
            out_lines.push(rendered);
        }

        // Status bar
        let file_label = self
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "[adsız]".to_string());
        let dirty_mark = if self.buffer.dirty { " ●" } else { "" };
        let mode_tag = match self.mode {
            EditorMode::Normal => "NORMAL",
            EditorMode::Search => "ARA",
            EditorMode::OpenPrompt => "AÇ",
            EditorMode::SaveAsPrompt => "KAYDET",
            EditorMode::ConfirmQuit => "ÇIKIŞ?",
            EditorMode::GotoLinePrompt => "SATIR",
            EditorMode::ReplaceSearchPrompt | EditorMode::ReplaceWithPrompt => "DEĞİŞTİR",
            EditorMode::QuickOpenPrompt => "HIZLI AÇ",
        };
        let tab_info = if self.tabs.len() > 1 {
            format!(" [{}/{}]", self.active_tab + 1, self.tabs.len())
        } else {
            String::new()
        };
        let left = format!(
            " [{}]{} {}{} ({})",
            mode_tag,
            tab_info,
            file_label,
            dirty_mark,
            self.language.label()
        );
        let right = format!(
            "Stn {}, Süt {} / {} ",
            self.buffer.cursor.row + 1,
            self.buffer.cursor.col + 1,
            self.buffer.line_count()
        );
        let left_len = left.chars().count();
        let right_len = right.chars().count();
        let gap = viewport_cols.saturating_sub(left_len + right_len);
        let status_bar = format!(
            "\x1b[30;46m{}{}{}\x1b[0m\x1b[K",
            truncate_chars(&left, viewport_cols),
            " ".repeat(gap),
            if left_len < viewport_cols {
                right.as_str()
            } else {
                ""
            }
        );
        out_lines.push(status_bar);

        // Prompt / help bar
        let bottom_line = match self.mode {
            EditorMode::Search => format!(
                "\x1b[1;33mAra:\x1b[0m {}  \x1b[90m({})\x1b[0m\x1b[K",
                self.search_query, self.status
            ),
            EditorMode::OpenPrompt => format!("\x1b[1;32mAç:\x1b[0m {}\x1b[K", self.prompt_input),
            EditorMode::SaveAsPrompt => {
                format!("\x1b[1;32mKaydet:\x1b[0m {}\x1b[K", self.prompt_input)
            }
            EditorMode::GotoLinePrompt => {
                format!("\x1b[1;36mSatıra git:\x1b[0m {}\x1b[K", self.prompt_input)
            }
            EditorMode::ReplaceSearchPrompt => {
                format!("\x1b[1;35mBul:\x1b[0m {}\x1b[K", self.prompt_input)
            }
            EditorMode::ReplaceWithPrompt => {
                format!("\x1b[1;35mDeğiştir (`{}` →):\x1b[0m {}\x1b[K", self.replace_from, self.prompt_input)
            }
            EditorMode::QuickOpenPrompt => {
                format!("\x1b[1;36mHızlı aç:\x1b[0m {}\x1b[K", self.prompt_input)
            }
            EditorMode::ConfirmQuit => format!("\x1b[1;31m{}\x1b[0m\x1b[K", self.status),
            EditorMode::Normal => format!(
                "\x1b[90m{}\x1b[0m\x1b[K",
                truncate_chars(&self.status, viewport_cols)
            ),
        };
        out_lines.push(bottom_line);

        let (cursor_row, cursor_col) = match self.mode {
            EditorMode::Search => (
                (viewport_rows.saturating_sub(1)) as u16,
                (5 + self.search_query.chars().count()).min(viewport_cols.saturating_sub(1)) as u16,
            ),
            EditorMode::OpenPrompt => (
                (viewport_rows.saturating_sub(1)) as u16,
                (4 + self.prompt_input.chars().count()).min(viewport_cols.saturating_sub(1)) as u16,
            ),
            EditorMode::SaveAsPrompt => (
                (viewport_rows.saturating_sub(1)) as u16,
                (8 + self.prompt_input.chars().count()).min(viewport_cols.saturating_sub(1)) as u16,
            ),
            EditorMode::GotoLinePrompt | EditorMode::ReplaceSearchPrompt | EditorMode::ReplaceWithPrompt | EditorMode::QuickOpenPrompt => (
                (viewport_rows.saturating_sub(1)) as u16,
                (12 + self.prompt_input.chars().count()).min(viewport_cols.saturating_sub(1)) as u16,
            ),
            EditorMode::Normal | EditorMode::ConfirmQuit => (
                self.buffer.cursor.row.saturating_sub(self.row_offset) as u16,
                (gutter_total + self.buffer.cursor.col.saturating_sub(self.col_offset))
                    .min(viewport_cols.saturating_sub(1)) as u16,
            ),
        };

        RenderedFrame {
            lines: out_lines,
            cursor_row,
            cursor_col,
        }
    }

    fn style_for_cell(&self, row: usize, col: usize, token: TokenKind) -> &'static str {
        if !self.search_matches.is_empty() {
            for (idx, m) in self.search_matches.iter().enumerate() {
                if m.row == row && col >= m.start_col && col < m.end_col {
                    return if self.active_match == Some(idx) {
                        "\x1b[30;46m" // active match: black on cyan
                    } else {
                        "\x1b[30;43m" // other match: black on yellow
                    };
                }
            }
        }
        token.ansi_fg()
    }
}

fn find_first_matching_file(dir: &Path, query_lower: &str, depth: usize) -> Option<PathBuf> {
    if depth > 4 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let path = entry.path();
        if path.is_file() {
            if path.display().to_string().to_ascii_lowercase().contains(query_lower) {
                return Some(path);
            }
        } else if path.is_dir() {
            dirs.push(path);
        }
    }
    for sub in dirs {
        if let Some(found) = find_first_matching_file(&sub, query_lower, depth + 1) {
            return Some(found);
        }
    }
    None
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}
