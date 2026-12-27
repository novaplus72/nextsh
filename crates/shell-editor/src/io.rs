use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

/// Platform-agnostic file storage backend (works on Linux, macOS, Windows, and WASI).
pub trait FileStore {
    fn read_to_string(&self, path: &Path) -> io::Result<String>;
    fn write_string(&mut self, path: &Path, contents: &str) -> io::Result<()>;
}

/// Standard filesystem backend backed by `std::fs` (native OS & WASI `wasm32-wasip1`).
#[derive(Debug, Default)]
pub struct StdFileStore;

impl FileStore for StdFileStore {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        const MAX_EDITOR_FILE_BYTES: u64 = 32 * 1024 * 1024;
        let meta = fs::metadata(path)?;
        if !meta.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Yalnızca düzenli dosyalar açılabilir"));
        }
        if meta.len() > MAX_EDITOR_FILE_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Dosya 32 MiB sınırını aşıyor"));
        }
        fs::read_to_string(path)
    }

    fn write_string(&mut self, path: &Path, contents: &str) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, contents)
    }
}

/// In-memory file store for headless tests and `wasm32-unknown-unknown` hosts.
#[derive(Debug, Default, Clone)]
pub struct MemoryFileStore {
    files: BTreeMap<String, String>,
}

impl MemoryFileStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: impl Into<String>, contents: impl Into<String>) {
        self.files.insert(path.into(), contents.into());
    }

    pub fn get(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(String::as_str)
    }
}

impl FileStore for MemoryFileStore {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        let key = path.to_string_lossy();
        self.files
            .get(key.as_ref())
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("Dosya bulunamadı: {}", key)))
    }

    fn write_string(&mut self, path: &Path, contents: &str) -> io::Result<()> {
        self.files
            .insert(path.to_string_lossy().into_owned(), contents.to_string());
        Ok(())
    }
}
