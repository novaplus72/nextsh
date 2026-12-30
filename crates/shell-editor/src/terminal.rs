use crate::editor::{Editor, EditorKey};
use crate::io::StdFileStore;
use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    self, disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use std::io::{self, stdout, Write};
use std::path::Path;

/// RAII guard that always restores terminal state on Linux, macOS, and Windows.
struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut out = stdout();
        if let Err(err) = execute!(out, EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(err);
        }
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let mut out = stdout();
        let _ = execute!(out, Show, DisableMouseCapture, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

/// Runs the interactive micro-inspired editor on Linux, macOS, and Windows.
pub fn run_terminal_editor(initial_path: Option<&Path>) -> io::Result<()> {
    let _guard = RawModeGuard::enter()?;
    let mut store = StdFileStore;
    let mut editor = Editor::new();
    if let Some(path) = initial_path {
        editor.open_with_store(&store, path);
    }

    let mut out = stdout();
    loop {
        let (cols, rows) = terminal::size().unwrap_or((80, 24));
        let frame = editor.render_ansi(rows as usize, cols as usize);

        execute!(out, Hide)?;
        for (idx, line) in frame.lines.iter().enumerate() {
            execute!(out, MoveTo(0, idx as u16))?;
            write!(out, "{}", line)?;
        }
        execute!(out, MoveTo(frame.cursor_col, frame.cursor_row), Show)?;
        out.flush()?;

        match event::read()? {
            Event::Key(key_ev) => {
                // Ignore KeyRelease events (important on Windows terminals).
                if matches!(key_ev.kind, KeyEventKind::Release) {
                    continue;
                }
                if let Some(ek) = map_key_event(key_ev) {
                    if editor.handle_key(&mut store, ek, rows as usize, cols as usize) {
                        break;
                    }
                }
            }
            Event::Mouse(mouse_ev) => match mouse_ev.kind {
                MouseEventKind::ScrollUp => {
                    editor.handle_key(&mut store, EditorKey::ScrollUp, rows as usize, cols as usize);
                }
                MouseEventKind::ScrollDown => {
                    editor.handle_key(
                        &mut store,
                        EditorKey::ScrollDown,
                        rows as usize,
                        cols as usize,
                    );
                }
                _ => {}
            },
            Event::Resize(new_cols, new_rows) => {
                editor.ensure_cursor_visible(new_rows as usize, new_cols as usize);
            }
            _ => {}
        }
    }

    Ok(())
}

fn map_key_event(ev: KeyEvent) -> Option<EditorKey> {
    if ev.modifiers.contains(KeyModifiers::CONTROL) {
        if let KeyCode::Char(c) = ev.code {
            return Some(EditorKey::Ctrl(c.to_ascii_lowercase()));
        }
    }
    if ev.modifiers.contains(KeyModifiers::ALT) {
        return match ev.code {
            KeyCode::Up => Some(EditorKey::AltUp),
            KeyCode::Down => Some(EditorKey::AltDown),
            KeyCode::Left => Some(EditorKey::AltLeft),
            KeyCode::Right => Some(EditorKey::AltRight),
            KeyCode::Char('/') => Some(EditorKey::Ctrl('/')),
            _ => None,
        };
    }
    match ev.code {
        KeyCode::Char(c) => Some(EditorKey::Char(c)),
        KeyCode::Enter => Some(EditorKey::Enter),
        KeyCode::Backspace => Some(EditorKey::Backspace),
        KeyCode::Delete => Some(EditorKey::Delete),
        KeyCode::Tab => Some(EditorKey::Tab),
        KeyCode::Esc => Some(EditorKey::Esc),
        KeyCode::Up => Some(EditorKey::Up),
        KeyCode::Down => Some(EditorKey::Down),
        KeyCode::Left => Some(EditorKey::Left),
        KeyCode::Right => Some(EditorKey::Right),
        KeyCode::Home => Some(EditorKey::Home),
        KeyCode::End => Some(EditorKey::End),
        KeyCode::PageUp => Some(EditorKey::PageUp),
        KeyCode::PageDown => Some(EditorKey::PageDown),
        KeyCode::F(n) => Some(EditorKey::F(n)),
        _ => None,
    }
}
