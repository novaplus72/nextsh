use crate::editor::{Editor, EditorKey, RenderedFrame};
use crate::io::{FileStore, StdFileStore};
use std::path::Path;

/// WASI / headless editor wrapper requiring zero OS-specific terminal syscalls.
///
/// Works on `wasm32-wasip1` (with `StdFileStore`) as well as custom host
/// runtimes (with `MemoryFileStore` or any `FileStore` implementation).
pub struct WasiEditor<S: FileStore = StdFileStore> {
    editor: Editor,
    store: S,
    viewport_rows: usize,
    viewport_cols: usize,
}

impl WasiEditor<StdFileStore> {
    pub fn new(viewport_rows: usize, viewport_cols: usize) -> Self {
        Self::with_store(StdFileStore, viewport_rows, viewport_cols)
    }
}

impl<S: FileStore> WasiEditor<S> {
    pub fn with_store(store: S, viewport_rows: usize, viewport_cols: usize) -> Self {
        Self {
            editor: Editor::new(),
            store,
            viewport_rows: viewport_rows.max(4),
            viewport_cols: viewport_cols.max(20),
        }
    }

    pub fn open(&mut self, path: &Path) {
        self.editor.open_with_store(&self.store, path);
    }

    pub fn save(&mut self, path: Option<&Path>) -> bool {
        self.editor.save_with_store(&mut self.store, path)
    }

    pub fn resize(&mut self, rows: usize, cols: usize) {
        self.viewport_rows = rows.max(4);
        self.viewport_cols = cols.max(20);
        self.editor
            .ensure_cursor_visible(self.viewport_rows, self.viewport_cols);
    }

    /// Feeds one key event. Returns `true` when the user requests exit (`Ctrl+Q`).
    pub fn feed_key(&mut self, key: EditorKey) -> bool {
        self.editor
            .handle_key(&mut self.store, key, self.viewport_rows, self.viewport_cols)
    }

    pub fn render_ansi(&self) -> RenderedFrame {
        self.editor
            .render_ansi(self.viewport_rows, self.viewport_cols)
    }

    pub fn contents(&self) -> String {
        self.editor.buffer.to_text()
    }

    pub fn is_dirty(&self) -> bool {
        self.editor.buffer.dirty
    }

    pub fn status_message(&self) -> &str {
        &self.editor.status
    }
}
