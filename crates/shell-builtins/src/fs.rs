use shell_core::{Command, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

const MAX_COPY_DEPTH: usize = 64;

pub fn register(ctx: &mut ExecutionContext) {
    let cmds: Vec<Arc<dyn Command>> = vec![
        Arc::new(CopyCmd),
        Arc::new(MoveCmd),
        Arc::new(FindCmd),
        Arc::new(SearchCmd),
    ];
    for cmd in cmds {
        ctx.register_command(cmd);
    }
}

struct CopyCmd;
impl Command for CopyCmd {
    fn name(&self) -> &str {
        "copy"
    }
    fn description(&self) -> &str {
        "Dosya veya dizini güvenli biçimde kopyalar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "copy <kaynak> <hedef>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let src = call.arg_string(0).ok_or_else(|| ShellError::new("COPY_ARGS", "Kullanım: `copy <kaynak> <hedef>`"))?;
        let dst = call.arg_string(1).ok_or_else(|| ShellError::new("COPY_ARGS", "Kullanım: `copy <kaynak> <hedef>`"))?;
        copy_recursive(Path::new(&src), Path::new(&dst), 0)
            .map_err(|e| ShellError::new("COPY_FAILED", format!("Kopyalama hatası: {}", e)).with_span(call.span))?;
        Ok(PipelineData::Empty)
    }
}

fn copy_recursive(src: &Path, dst: &Path, depth: usize) -> io::Result<()> {
    if depth > MAX_COPY_DEPTH {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Maksimum dizin derinliği aşıldı"));
    }
    // Use symlink_metadata to avoid following symlink cycles during recursive copy.
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()), depth + 1)?;
        }
    } else {
        let target = if dst.is_dir() {
            dst.join(src.file_name().unwrap_or_default())
        } else {
            dst.to_path_buf()
        };
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::copy(src, target)?;
    }
    Ok(())
}

struct MoveCmd;
impl Command for MoveCmd {
    fn name(&self) -> &str {
        "move"
    }
    fn description(&self) -> &str {
        "Dosya veya dizini taşır / yeniden adlandırır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "move <kaynak> <hedef>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let src = call.arg_string(0).ok_or_else(|| ShellError::new("MOVE_ARGS", "Kullanım: `move <kaynak> <hedef>`"))?;
        let dst = call.arg_string(1).ok_or_else(|| ShellError::new("MOVE_ARGS", "Kullanım: `move <kaynak> <hedef>`"))?;
        let src_p = Path::new(&src);
        let dst_p = Path::new(&dst);
        if fs::rename(src_p, dst_p).is_err() {
            copy_recursive(src_p, dst_p, 0)
                .map_err(|e| ShellError::new("MOVE_FAILED", format!("Taşıma hatası: {}", e)).with_span(call.span))?;
            let remove_res = if src_p.is_dir() {
                fs::remove_dir_all(src_p)
            } else {
                fs::remove_file(src_p)
            };
            remove_res.map_err(|e| {
                ShellError::new("MOVE_CLEANUP_FAILED", format!("Kaynak silinemedi: {}", e)).with_span(call.span)
            })?;
        }
        Ok(PipelineData::Empty)
    }
}

struct FindCmd;
impl Command for FindCmd {
    fn name(&self) -> &str {
        "find"
    }
    fn description(&self) -> &str {
        "Belirtilen dizinde dosya ve klasörleri ada göre arar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "find <desen> [dizin]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let pattern = call.arg_string(0).unwrap_or_default();
        let root = call.arg_string(1).unwrap_or_else(|| ".".to_string());
        let mut results = Vec::new();
        walk_find(Path::new(&root), &pattern, &mut results, 0);
        Ok(PipelineData::Value(Value::List(results)))
    }
}

fn walk_find(dir: &Path, pattern: &str, out: &mut Vec<Value>, depth: usize) {
    if depth > MAX_COPY_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if pattern.is_empty() || name.contains(pattern) {
            let mut rec = BTreeMap::new();
            rec.insert("path".to_string(), Value::String(path.display().to_string()));
            rec.insert(
                "type".to_string(),
                Value::String(if meta.is_dir() { "dir" } else { "file" }.to_string()),
            );
            rec.insert("size".to_string(), Value::Int(meta.len() as i64));
            out.push(Value::Record(rec));
        }
        if meta.is_dir() {
            walk_find(&path, pattern, out, depth + 1);
        }
    }
}

struct SearchCmd;
impl Command for SearchCmd {
    fn name(&self) -> &str {
        "search"
    }
    fn description(&self) -> &str {
        "Dosya içeriklerinde metin arar ve tablo olarak döndürür"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "search <metin> [dizin]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let needle = call.arg_string(0).ok_or_else(|| {
            ShellError::new("SEARCH_ARGS", "Kullanım: `search <metin> [dizin]`").with_span(call.span)
        })?;
        let root = call.arg_string(1).unwrap_or_else(|| ".".to_string());
        let mut matches = Vec::new();
        walk_search(Path::new(&root), &needle, &mut matches, 0);
        Ok(PipelineData::Value(Value::List(matches)))
    }
}

fn walk_search(dir: &Path, needle: &str, out: &mut Vec<Value>, depth: usize) {
    if depth > MAX_COPY_DEPTH {
        return;
    }
    if dir.is_file() {
        search_file(dir, needle, out);
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if entry.file_name() == ".git" || entry.file_name() == "target" {
                continue;
            }
            walk_search(&path, needle, out, depth + 1);
        } else {
            search_file(&path, needle, out);
        }
    }
}

fn search_file(path: &Path, needle: &str, out: &mut Vec<Value>) {
    const MAX_SEARCH_FILE_BYTES: u64 = 8 * 1024 * 1024;
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if !meta.is_file() || meta.len() > MAX_SEARCH_FILE_BYTES {
        return;
    }
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };
    for (idx, line) in content.lines().enumerate() {
        if line.contains(needle) {
            let mut rec = BTreeMap::new();
            rec.insert("file".to_string(), Value::String(path.display().to_string()));
            rec.insert("line".to_string(), Value::Int((idx + 1) as i64));
            rec.insert("text".to_string(), Value::String(line.trim().to_string()));
            out.push(Value::Record(rec));
        }
    }
}
