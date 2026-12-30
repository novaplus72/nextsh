pub mod buffer;
pub mod editor;
pub mod highlight;
pub mod io;
pub mod wasi;

#[cfg(feature = "shell")]
pub mod command;

#[cfg(not(target_arch = "wasm32"))]
pub mod terminal;

pub use buffer::{Position, SearchMatch, TextBuffer};
pub use editor::{Editor, EditorKey, EditorMode, RenderedFrame};
pub use highlight::{tokenize_line, Language, TokenKind};
pub use io::{FileStore, MemoryFileStore, StdFileStore};
pub use wasi::WasiEditor;

#[cfg(feature = "shell")]
pub use command::register;

#[cfg(not(target_arch = "wasm32"))]
pub use terminal::run_terminal_editor;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn undo_redo_roundtrip() {
        let mut buf = TextBuffer::from_text("merhaba");
        buf.move_end();
        buf.insert_char('!');
        assert_eq!(buf.to_text(), "merhaba!");
        assert!(buf.dirty);
        assert!(buf.undo());
        assert_eq!(buf.to_text(), "merhaba");
        assert!(!buf.dirty);
        assert!(buf.redo());
        assert_eq!(buf.to_text(), "merhaba!");
    }

    #[test]
    fn incremental_search_and_navigation() {
        let mut store = MemoryFileStore::new();
        store.insert("demo.rs", "fn main() {\n    let foo = 1;\n    let FOO = 2;\n}");
        let mut wasi = WasiEditor::with_store(store, 12, 60);
        wasi.open(Path::new("demo.rs"));
        wasi.feed_key(EditorKey::Ctrl('f'));
        for ch in "foo".chars() {
            wasi.feed_key(EditorKey::Char(ch));
        }
        assert!(wasi.status_message().contains("1/2"));
        wasi.feed_key(EditorKey::Enter);
        assert!(wasi.status_message().contains("2/2"));
    }

    #[test]
    fn syntax_highlighting_rust_keywords_and_strings() {
        let mut in_comment = false;
        let tokens = tokenize_line(Language::Rust, r#"fn main() { let s = "hi"; }"#, &mut in_comment);
        assert_eq!(tokens[0], TokenKind::Keyword); // 'f' in fn
        assert_eq!(tokens[3], TokenKind::Function); // 'm' in main(
        assert!(tokens.contains(&TokenKind::String));
    }

    #[test]
    fn open_edit_save_in_memory() {
        let mut store = MemoryFileStore::new();
        store.insert("note.txt", "eski");
        let mut ed = Editor::new();
        ed.open_with_store(&store, Path::new("note.txt"));
        ed.handle_key(&mut store, EditorKey::End, 20, 60);
        ed.handle_key(&mut store, EditorKey::Char('!'), 20, 60);
        assert!(!ed.handle_key(&mut store, EditorKey::Ctrl('s'), 20, 60));
        assert_eq!(store.get("note.txt"), Some("eski!"));
        assert!(!ed.buffer.dirty);
    }

    #[test]
    fn confirm_quit_when_dirty() {
        let mut store = MemoryFileStore::new();
        let mut ed = Editor::new();
        ed.handle_key(&mut store, EditorKey::Char('a'), 20, 60);
        assert!(!ed.handle_key(&mut store, EditorKey::Ctrl('q'), 20, 60));
        assert_eq!(ed.mode, EditorMode::ConfirmQuit);
        assert!(ed.handle_key(&mut store, EditorKey::Char('y'), 20, 60));
    }

    #[test]
    fn toggle_line_comment_and_move_lines() {
        let mut buf = TextBuffer::from_text("let a = 1;\nlet b = 2;");
        buf.toggle_line_comment("//");
        assert_eq!(buf.line(0), "// let a = 1;");
        buf.toggle_line_comment("//");
        assert_eq!(buf.line(0), "let a = 1;");
        assert!(buf.move_line_down());
        assert_eq!(buf.line(0), "let b = 2;");
        assert_eq!(buf.line(1), "let a = 1;");
        assert!(buf.move_line_up());
        assert_eq!(buf.line(0), "let a = 1;");
    }

    #[test]
    fn backspace_deletes_empty_auto_pair() {
        let mut buf = TextBuffer::from_text("()");
        buf.cursor = Position { row: 0, col: 1 };
        assert!(buf.backspace_pair());
        assert_eq!(buf.to_text(), "");
    }
}
