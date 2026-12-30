use crate::command::{Command, CompletionSpec, EvaluatedCall, Signature};
use crate::context::ExecutionContext;
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub fn register_default_builtins(ctx: &mut ExecutionContext) {
    let cmds: Vec<Arc<dyn Command>> = vec![
        Arc::new(CdCmd),
        Arc::new(PwdCmd),
        Arc::new(EchoCmd),
        Arc::new(EnvCmd),
        Arc::new(ExportCmd),
        Arc::new(UnaliasCmd),
        Arc::new(WhichCmd),
        Arc::new(SourceCmd),
        Arc::new(HistoryCmd),
        Arc::new(ClearCmd),
        Arc::new(HelpCmd),
        Arc::new(ExitCmd),
        Arc::new(LinesCmd),
        Arc::new(LengthCmd),
        Arc::new(FirstCmd),
        Arc::new(LastCmd),
        Arc::new(MkdirCmd),
        Arc::new(TouchCmd),
        Arc::new(DateCmd),
        Arc::new(SleepCmd),
        Arc::new(JobsCmd),
        Arc::new(FgCmd),
        Arc::new(BgCmd),
        Arc::new(StatCmd),
        Arc::new(WcCmd),
        Arc::new(ZCmd),
    ];
    for cmd in cmds {
        ctx.register_command(cmd);
    }
}

struct CdCmd;
impl Command for CdCmd {
    fn name(&self) -> &str {
        "cd"
    }
    fn description(&self) -> &str {
        "Çalışma dizinini değiştirir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "cd [dizin]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let prev = std::env::current_dir().ok();
        let target = match call.arg_string(0) {
            Some(p) if p == "-" => {
                let old = std::env::var("OLDPWD").map_err(|_| {
                    ShellError::new("OLDPWD_NOT_SET", "Önceki dizin (OLDPWD) tanımlı değil")
                        .with_span(call.span)
                })?;
                PathBuf::from(old)
            }
            Some(p) if p == "~" => home_dir()?,
            Some(p) if p.starts_with("~/") => home_dir()?.join(&p[2..]),
            Some(p) => PathBuf::from(p),
            None => home_dir()?,
        };
        std::env::set_current_dir(&target).map_err(|e| {
            ShellError::new("CD_FAILED", format!("`{}` dizinine geçilemedi: {}", target.display(), e))
                .with_span(call.span)
        })?;
        if let Some(p) = prev {
            std::env::set_var("OLDPWD", p.display().to_string());
        }
        if let Ok(new_dir) = std::env::current_dir() {
            record_z_dir(&new_dir);
        }
        Ok(PipelineData::Empty)
    }
}

fn home_dir() -> Result<PathBuf, ShellError> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| ShellError::new("HOME_NOT_SET", "HOME ortam değişkeni bulunamadı"))
}

struct PwdCmd;
impl Command for PwdCmd {
    fn name(&self) -> &str {
        "pwd"
    }
    fn description(&self) -> &str {
        "Mevcut çalışma dizinini gösterir"
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let dir = std::env::current_dir()
            .map_err(|e| ShellError::new("PWD_FAILED", format!("Çalışma dizini okunamadı: {}", e)).with_span(call.span))?;
        Ok(PipelineData::Value(Value::String(dir.display().to_string())))
    }
}

struct EchoCmd;
impl Command for EchoCmd {
    fn name(&self) -> &str {
        "echo"
    }
    fn description(&self) -> &str {
        "Argümanları çıktı olarak üretir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "echo [değer...]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if call.args.is_empty() {
            return Ok(PipelineData::Value(Value::String(String::new())));
        }
        if call.args.len() == 1 {
            return Ok(PipelineData::Value(call.args[0].clone()));
        }
        let joined = call
            .args
            .iter()
            .map(Value::to_plain_string)
            .collect::<Vec<_>>()
            .join(" ");
        Ok(PipelineData::Value(Value::String(joined)))
    }
}

struct EnvCmd;
impl Command for EnvCmd {
    fn name(&self) -> &str {
        "env"
    }
    fn description(&self) -> &str {
        "Ortam değişkenlerini yapılandırılmış tablo olarak listeler"
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let mut records = Vec::new();
        for (k, v) in std::env::vars() {
            let mut rec = BTreeMap::new();
            rec.insert("name".to_string(), Value::String(k));
            rec.insert("value".to_string(), Value::String(v));
            records.push(Value::Record(rec));
        }
        records.sort_by(|a, b| match (a, b) {
            (Value::Record(ma), Value::Record(mb)) => {
                ma.get("name").map(Value::to_plain_string).cmp(&mb.get("name").map(Value::to_plain_string))
            }
            _ => std::cmp::Ordering::Equal,
        });
        Ok(PipelineData::Value(Value::List(records)))
    }
}

struct ExportCmd;
impl Command for ExportCmd {
    fn name(&self) -> &str {
        "export"
    }
    fn description(&self) -> &str {
        "Ortam değişkeni tanımlar (export ANAHTAR=DEĞER)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "export <ANAHTAR> <DEĞER> veya export <ANAHTAR=DEĞER>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let first = call.arg_string(0).ok_or_else(|| {
            ShellError::new("EXPORT_ARGS", "Kullanım: `export ANAHTAR DEĞER` veya `export ANAHTAR=DEĞER`")
                .with_span(call.span)
        })?;
        let (key, val) = if let Some((k, v)) = first.split_once('=') {
            (k.to_string(), v.to_string())
        } else {
            let v = call.arg_string(1).ok_or_else(|| {
                ShellError::new("EXPORT_ARGS", "Değer belirtin: `export ANAHTAR DEĞER`").with_span(call.span)
            })?;
            (first, v)
        };
        let mut chars = key.chars();
        let valid_key = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid_key {
            return Err(ShellError::new("EXPORT_KEY", format!("Geçersiz ortam değişkeni adı: `{}`", key)).with_span(call.span));
        }
        if val.contains('\0') {
            return Err(ShellError::new("EXPORT_VAL", "Ortam değişkeni değeri NUL baytı içeremez").with_span(call.span));
        }
        std::env::set_var(&key, &val);
        Ok(PipelineData::Value(Value::String(format!("{}={}", key, val))))
    }
}

struct UnaliasCmd;
impl Command for UnaliasCmd {
    fn name(&self) -> &str {
        "unalias"
    }
    fn description(&self) -> &str {
        "Tanımlı bir alias'ı kaldırır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "unalias <ad>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let name = call.arg_string(0).ok_or_else(|| {
            ShellError::new("UNALIAS_ARGS", "Kullanım: `unalias <ad>`").with_span(call.span)
        })?;
        if ctx.aliases.remove(&name).is_none() {
            return Err(ShellError::new("UNALIAS_NOT_FOUND", format!("Alias bulunamadı: `{}`", name))
                .with_span(call.span));
        }
        Ok(PipelineData::Empty)
    }
}

struct WhichCmd;
impl Command for WhichCmd {
    fn name(&self) -> &str {
        "which"
    }
    fn description(&self) -> &str {
        "Bir komutun yerleşik, alias, fonksiyon veya $PATH konumunu gösterir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "which <komut>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let target = call.arg_string(0).ok_or_else(|| {
            ShellError::new("WHICH_ARGS", "Kullanım: `which <komut>`").with_span(call.span)
        })?;

        if let Some(expansion) = ctx.aliases.get(&target) {
            return Ok(PipelineData::Value(Value::String(format!(
                "{}: alias -> {}",
                target,
                expansion.join(" ")
            ))));
        }
        if ctx.functions.contains_key(&target) {
            return Ok(PipelineData::Value(Value::String(format!(
                "{}: kullanıcı fonksiyonu (def)",
                target
            ))));
        }
        if ctx.commands.contains_key(&target) {
            return Ok(PipelineData::Value(Value::String(format!(
                "{}: yerleşik komut",
                target
            ))));
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(&target);
                if candidate.is_file() && is_executable_file(&candidate) {
                    return Ok(PipelineData::Value(Value::String(
                        candidate.display().to_string(),
                    )));
                }
            }
        }
        Err(ShellError::new("WHICH_NOT_FOUND", format!("Komut bulunamadı: `{}`", target))
            .with_span(call.span))
    }
}

#[cfg(unix)]
fn is_executable_file(path: &std::path::Path) -> bool {
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable_file(_path: &std::path::Path) -> bool {
    true
}

struct SourceCmd;
impl Command for SourceCmd {
    fn name(&self) -> &str {
        "source"
    }
    fn description(&self) -> &str {
        "Bir betik dosyasını mevcut oturumda çalıştırır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "source <dosya.nsh>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let path = call.arg_string(0).ok_or_else(|| {
            ShellError::new("SOURCE_ARGS", "Kullanım: `source <dosya>`").with_span(call.span)
        })?;
        const MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024;
        let meta = fs::metadata(&path).map_err(|e| {
            ShellError::new("SOURCE_FAILED", format!("`{}` denetlenemedi: {}", path, e)).with_span(call.span)
        })?;
        if !meta.is_file() {
            return Err(ShellError::new("SOURCE_NOT_FILE", format!("`{}` düzenli bir dosya değil", path)).with_span(call.span));
        }
        if meta.len() > MAX_SOURCE_BYTES {
            return Err(ShellError::new("SOURCE_TOO_LARGE", "Betik dosyası 2 MiB sınırını aşıyor").with_span(call.span));
        }
        let content = fs::read_to_string(&path).map_err(|e| {
            ShellError::new("SOURCE_READ", format!("`{}` okunamadı: {}", path, e)).with_span(call.span)
        })?;
        crate::execute(ctx, &content)
    }
}

struct HistoryCmd;
impl Command for HistoryCmd {
    fn name(&self) -> &str {
        "history"
    }
    fn description(&self) -> &str {
        "Kalıcı komut geçmişini tablo olarak listeler veya filtreler"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "history [arama]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let filter = call.arg_string(0).unwrap_or_default().to_ascii_lowercase();
        let Some(base) = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        else {
            return Ok(PipelineData::Value(Value::String("Geçmiş dizini bulunamadı.".to_string())));
        };
        let path = base.join("nextsh").join("history.txt");
        let content = fs::read_to_string(path).unwrap_or_default();
        let mut rows = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            if !filter.is_empty() && !line.to_ascii_lowercase().contains(&filter) {
                continue;
            }
            let mut rec = BTreeMap::new();
            rec.insert("id".to_string(), Value::Int((idx + 1) as i64));
            rec.insert("command".to_string(), Value::String(line.to_string()));
            rows.push(Value::Record(rec));
        }
        if rows.is_empty() {
            return Ok(PipelineData::Value(Value::String("Eşleşen geçmiş kaydı yok.".to_string())));
        }
        Ok(PipelineData::Value(Value::List(rows)))
    }
}

struct ClearCmd;
impl Command for ClearCmd {
    fn name(&self) -> &str {
        "clear"
    }
    fn description(&self) -> &str {
        "Terminal ekranını temizler"
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        print!("\x1b[2J\x1b[H");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        Ok(PipelineData::Empty)
    }
}

struct HelpCmd;
impl Command for HelpCmd {
    fn name(&self) -> &str {
        "help"
    }
    fn description(&self) -> &str {
        "Yerleşik komutlar hakkında yardım gösterir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "help [komut]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![CompletionSpec {
            value: "help".to_string(),
            description: "Komut yardımı".to_string(),
        }]
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if let Some(target) = call.arg_string(0) {
            if let Some(cmd) = ctx.commands.get(&target) {
                let sig = cmd.signature();
                let mut text = format!("{}: {}", cmd.name(), cmd.description());
                if !sig.usage.is_empty() {
                    text.push_str(&format!("\nKullanım: {}", sig.usage));
                }
                if !sig.flags.is_empty() {
                    text.push_str(&format!("\nSeçenekler: {}", sig.flags.join(", ")));
                }
                return Ok(PipelineData::Value(Value::String(text)));
            }
            return Err(ShellError::new("HELP_NOT_FOUND", format!("Yerleşik komut bulunamadı: `{}`", target))
                .with_span(call.span));
        }

        let mut rows = Vec::new();
        for name in ctx.command_names() {
            if let Some(cmd) = ctx.commands.get(&name) {
                let mut rec = BTreeMap::new();
                rec.insert("command".to_string(), Value::String(cmd.name().to_string()));
                rec.insert("description".to_string(), Value::String(cmd.description().to_string()));
                rows.push(Value::Record(rec));
            }
        }
        Ok(PipelineData::Value(Value::List(rows)))
    }
}

struct ExitCmd;
impl Command for ExitCmd {
    fn name(&self) -> &str {
        "exit"
    }
    fn description(&self) -> &str {
        "Shell oturumunu sonlandırır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "exit [kod]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if let Some(code) = call.arg_int(0) {
            ctx.last_exit_code = code as i32;
        }
        ctx.should_exit = true;
        Ok(PipelineData::Empty)
    }
}

struct LinesCmd;
impl Command for LinesCmd {
    fn name(&self) -> &str {
        "lines"
    }
    fn description(&self) -> &str {
        "Metin akışını satır listesine dönüştürür"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "lines".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let text = input.into_value().to_plain_string();
        let items: Vec<Value> = text.lines().map(|l| Value::String(l.to_string())).collect();
        Ok(PipelineData::Value(Value::List(items)))
    }
}

struct LengthCmd;
impl Command for LengthCmd {
    fn name(&self) -> &str {
        "length"
    }
    fn description(&self) -> &str {
        "Liste, kayıt veya metin uzunluğunu döndürür"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "length".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let len = match input.into_value() {
            Value::Nothing => 0,
            Value::List(items) => items.len(),
            Value::Record(map) => map.len(),
            Value::String(s) => s.chars().count(),
            Value::Binary(b) => b.len(),
            _ => 1,
        };
        Ok(PipelineData::Value(Value::Int(len as i64)))
    }
}

struct FirstCmd;
impl Command for FirstCmd {
    fn name(&self) -> &str {
        "first"
    }
    fn description(&self) -> &str {
        "Listedeki ilk N öğeyi seçer"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "first [adet]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let n = call.arg_int(0).unwrap_or(1).max(0) as usize;
        match input.into_value() {
            Value::List(items) => {
                let slice: Vec<Value> = items.into_iter().take(n).collect();
                Ok(PipelineData::Value(Value::List(slice)))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct LastCmd;
impl Command for LastCmd {
    fn name(&self) -> &str {
        "last"
    }
    fn description(&self) -> &str {
        "Listedeki son N öğeyi seçer"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "last [adet]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let n = call.arg_int(0).unwrap_or(1).max(0) as usize;
        match input.into_value() {
            Value::List(items) => {
                let start = items.len().saturating_sub(n);
                let slice: Vec<Value> = items.into_iter().skip(start).collect();
                Ok(PipelineData::Value(Value::List(slice)))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct MkdirCmd;
impl Command for MkdirCmd {
    fn name(&self) -> &str {
        "mkdir"
    }
    fn description(&self) -> &str {
        "Bir veya daha fazla dizin oluşturur (üst dizinler dahil)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "mkdir <dizin...>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if call.args.is_empty() {
            return Err(ShellError::new("MKDIR_ARGS", "Kullanım: `mkdir <dizin...>`").with_span(call.span));
        }
        for arg in &call.args {
            let dir = arg.to_plain_string();
            fs::create_dir_all(&dir).map_err(|e| {
                ShellError::new("MKDIR_FAILED", format!("`{}` oluşturulamadı: {}", dir, e))
                    .with_span(call.span)
            })?;
        }
        Ok(PipelineData::Empty)
    }
}

struct TouchCmd;
impl Command for TouchCmd {
    fn name(&self) -> &str {
        "touch"
    }
    fn description(&self) -> &str {
        "Boş dosya oluşturur veya mevcut dosyanın varlığını doğrular"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "touch <dosya...>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if call.args.is_empty() {
            return Err(ShellError::new("TOUCH_ARGS", "Kullanım: `touch <dosya...>`").with_span(call.span));
        }
        for arg in &call.args {
            let path = arg.to_plain_string();
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .map_err(|e| {
                    ShellError::new("TOUCH_FAILED", format!("`{}` açılamadı: {}", path, e))
                        .with_span(call.span)
                })?;
        }
        Ok(PipelineData::Empty)
    }
}

struct DateCmd;
impl Command for DateCmd {
    fn name(&self) -> &str {
        "date"
    }
    fn description(&self) -> &str {
        "Geçerli UTC zaman damgasını (YYYY-MM-DD HH:MM:SS) ve epoch saniyesini döndürür"
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let (y, m, d, h, min, sec) = epoch_to_utc(secs);
        Ok(PipelineData::Value(Value::String(format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            y, m, d, h, min, sec
        ))))
    }
}

fn epoch_to_utc(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let sec = (secs % 60) as u32;
    let total_min = secs / 60;
    let min = (total_min % 60) as u32;
    let total_hours = total_min / 60;
    let hour = (total_hours % 24) as u32;
    let z = (total_hours / 24) as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hour, min, sec)
}

struct SleepCmd;
impl Command for SleepCmd {
    fn name(&self) -> &str {
        "sleep"
    }
    fn description(&self) -> &str {
        "Belirtilen milisaniye kadar bekler"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "sleep <milisaniye>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let ms = call.arg_int(0).ok_or_else(|| {
            ShellError::new("SLEEP_ARGS", "Kullanım: `sleep <milisaniye>`").with_span(call.span)
        })?;
        let clamped = ms.clamp(0, 60_000) as u64;
        std::thread::sleep(std::time::Duration::from_millis(clamped));
        Ok(PipelineData::Empty)
    }
}

struct JobsCmd;
impl Command for JobsCmd {
    fn name(&self) -> &str {
        "jobs"
    }
    fn description(&self) -> &str {
        "Arka planda çalışan işleri listeler"
    }
    fn run(&self, ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let mut rows = Vec::new();
        let mut remaining = Vec::new();
        for mut job in ctx.jobs.drain(..) {
            let (status, is_alive) = match job.child.try_wait() {
                Ok(Some(st)) => (format!("bitti ({})", st.code().unwrap_or(0)), false),
                Ok(None) => ("çalışıyor".to_string(), true),
                Err(_) => ("bilinmiyor".to_string(), false),
            };
            let mut rec = BTreeMap::new();
            rec.insert("id".to_string(), Value::Int(job.id as i64));
            rec.insert("pid".to_string(), Value::Int(job.child.id() as i64));
            rec.insert("status".to_string(), Value::String(status));
            rec.insert("command".to_string(), Value::String(job.command.clone()));
            rows.push(Value::Record(rec));
            if is_alive {
                remaining.push(job);
            }
        }
        ctx.jobs = remaining;
        if rows.is_empty() {
            return Ok(PipelineData::Value(Value::String("Arka planda çalışan iş yok.".to_string())));
        }
        Ok(PipelineData::Value(Value::List(rows)))
    }
}

struct FgCmd;
impl Command for FgCmd {
    fn name(&self) -> &str {
        "fg"
    }
    fn description(&self) -> &str {
        "Arka plan işini ön plana alıp tamamlanmasını bekler"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "fg [iş_id]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if ctx.jobs.is_empty() {
            return Err(ShellError::new("FG_EMPTY", "Ön plana alınacak iş yok").with_span(call.span));
        }
        let target_id = call.arg_int(0).map(|n| n as usize);
        let idx = if let Some(id) = target_id {
            ctx.jobs.iter().position(|j| j.id == id).ok_or_else(|| {
                ShellError::new("FG_NOT_FOUND", format!("İş bulunamadı: #{}", id)).with_span(call.span)
            })?
        } else {
            ctx.jobs.len() - 1
        };
        let mut job = ctx.jobs.remove(idx);
        let st = job.child.wait().map_err(|e| {
            ShellError::new("FG_WAIT", format!("İş beklenemedi: {}", e)).with_span(call.span)
        })?;
        ctx.last_exit_code = st.code().unwrap_or(1);
        Ok(PipelineData::Value(Value::String(format!(
            "[{}] {} tamamlandı (çıkış: {})",
            job.id, job.command, ctx.last_exit_code
        ))))
    }
}

struct BgCmd;
impl Command for BgCmd {
    fn name(&self) -> &str {
        "bg"
    }
    fn description(&self) -> &str {
        "Duraklatılmış veya izlenen arka plan işinin durumunu gösterir"
    }
    fn run(&self, ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        if let Some(job) = ctx.jobs.last() {
            Ok(PipelineData::Value(Value::String(format!(
                "[{}] arka planda: {} (PID {})",
                job.id,
                job.command,
                job.child.id()
            ))))
        } else {
            Ok(PipelineData::Value(Value::String("Arka plan işi yok.".to_string())))
        }
    }
}

struct StatCmd;
impl Command for StatCmd {
    fn name(&self) -> &str {
        "stat"
    }
    fn description(&self) -> &str {
        "Dosya veya dizin bilgisini yapılandırılmış kayıt olarak gösterir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "stat <yol>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let path = call.arg_string(0).ok_or_else(|| {
            ShellError::new("STAT_ARGS", "Kullanım: `stat <yol>`").with_span(call.span)
        })?;
        let meta = fs::symlink_metadata(&path).map_err(|e| {
            ShellError::new("STAT_FAILED", format!("`{}` okunamadı: {}", path, e)).with_span(call.span)
        })?;
        let kind = if meta.file_type().is_symlink() {
            "symlink"
        } else if meta.is_dir() {
            "dir"
        } else if meta.is_file() {
            "file"
        } else {
            "other"
        };
        let mut rec = BTreeMap::new();
        rec.insert("path".to_string(), Value::String(path));
        rec.insert("type".to_string(), Value::String(kind.to_string()));
        rec.insert("size_bytes".to_string(), Value::Int(meta.len() as i64));
        rec.insert("readonly".to_string(), Value::Bool(meta.permissions().readonly()));
        Ok(PipelineData::Value(Value::Record(rec)))
    }
}

struct WcCmd;
impl Command for WcCmd {
    fn name(&self) -> &str {
        "wc"
    }
    fn description(&self) -> &str {
        "Satır, kelime, karakter ve bayt sayısını hesaplar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "wc [dosya]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let text = if let Some(path) = call.arg_string(0) {
            const MAX_WC_BYTES: u64 = 32 * 1024 * 1024;
            let meta = fs::metadata(&path).map_err(|e| {
                ShellError::new("WC_FAILED", format!("`{}` denetlenemedi: {}", path, e)).with_span(call.span)
            })?;
            if !meta.is_file() || meta.len() > MAX_WC_BYTES {
                return Err(ShellError::new("WC_LIMIT", "Dosya düzenli değil veya 32 MiB sınırını aşıyor").with_span(call.span));
            }
            fs::read_to_string(&path).map_err(|e| {
                ShellError::new("WC_READ", format!("`{}` okunamadı: {}", path, e)).with_span(call.span)
            })?
        } else {
            input.into_value().to_plain_string()
        };
        let mut rec = BTreeMap::new();
        rec.insert("lines".to_string(), Value::Int(text.lines().count() as i64));
        rec.insert("words".to_string(), Value::Int(text.split_whitespace().count() as i64));
        rec.insert("chars".to_string(), Value::Int(text.chars().count() as i64));
        rec.insert("bytes".to_string(), Value::Int(text.len() as i64));
        Ok(PipelineData::Value(Value::Record(rec)))
    }
}

fn z_store_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("nextsh").join("zoxide.tsv"))
}

fn load_z_entries() -> Vec<(String, u64)> {
    let Some(path) = z_store_path() else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for line in content.lines() {
        if let Some((score_str, dir)) = line.split_once('\t') {
            if let Ok(score) = score_str.trim().parse::<u64>() {
                if !dir.trim().is_empty() {
                    entries.push((dir.to_string(), score));
                }
            }
        }
    }
    entries
}

fn save_z_entries(entries: &[(String, u64)]) {
    let Some(path) = z_store_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut sorted: Vec<&(String, u64)> = entries.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted.truncate(200);
    let body = sorted
        .into_iter()
        .map(|(dir, score)| format!("{}\t{}", score, dir))
        .collect::<Vec<_>>()
        .join("\n");
    let _ = fs::write(path, body);
}

pub fn record_z_dir(dir: &std::path::Path) {
    let dir_str = dir.display().to_string();
    if dir_str.trim().is_empty() || dir_str.contains('\t') || dir_str.contains('\n') {
        return;
    }
    let mut entries = load_z_entries();
    if let Some((_, score)) = entries.iter_mut().find(|(d, _)| d == &dir_str) {
        *score = score.saturating_add(1);
    } else {
        entries.push((dir_str, 1));
    }
    save_z_entries(&entries);
}

fn best_z_match(entries: &[(String, u64)], query: &str) -> Option<String> {
    let q = query.to_ascii_lowercase();
    entries
        .iter()
        .filter(|(dir, _)| dir.to_ascii_lowercase().contains(&q))
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.len().cmp(&b.0.len()).reverse()))
        .map(|(dir, _)| dir.clone())
}

struct ZCmd;
impl Command for ZCmd {
    fn name(&self) -> &str {
        "z"
    }
    fn description(&self) -> &str {
        "Sık gidilen dizinlere akıllı atlama yapar (zoxide benzeri)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "z [parça | -l | --add <yol>]".to_string(),
            flags: vec!["-l".to_string(), "--add".to_string()],
            accepts_pipeline_input: false,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "-l".to_string(), description: "Kayıtlı dizinleri sıralı listele".to_string() },
            CompletionSpec { value: "--add".to_string(), description: "Dizini manuel ekle".to_string() },
        ]
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let first = call.arg_string(0);
        if first.as_deref() == Some("-l") || first.is_none() {
            let mut entries = load_z_entries();
            entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let rows: Vec<Value> = entries
                .into_iter()
                .map(|(dir, score)| {
                    let mut m = BTreeMap::new();
                    m.insert("score".to_string(), Value::Int(score as i64));
                    m.insert("path".to_string(), Value::String(dir));
                    Value::Record(m)
                })
                .collect();
            if rows.is_empty() {
                return Ok(PipelineData::Value(Value::String("Henüz kayıtlı dizin yok (`cd` ile gezindikçe dolar).".to_string())));
            }
            return Ok(PipelineData::Value(Value::List(rows)));
        }
        if first.as_deref() == Some("--add") {
            let path = call.arg_string(1).ok_or_else(|| {
                ShellError::new("Z_ARGS", "Kullanım: `z --add <yol>`").with_span(call.span)
            })?;
            let pb = PathBuf::from(&path);
            if !pb.is_dir() {
                return Err(ShellError::new("Z_NOT_DIR", format!("`{}` bir dizin değil", path)).with_span(call.span));
            }
            record_z_dir(&pb);
            return Ok(PipelineData::Value(Value::String(format!("Eklendi: {}", path))));
        }
        let query = first.unwrap_or_default();
        let entries = load_z_entries();
        let Some(target) = best_z_match(&entries, &query) else {
            return Err(ShellError::new("Z_NO_MATCH", format!("`{}` ile eşleşen kayıtlı dizin bulunamadı", query)).with_span(call.span));
        };
        let prev = std::env::current_dir().ok();
        std::env::set_current_dir(&target).map_err(|e| {
            ShellError::new("CD_FAILED", format!("`{}` dizinine geçilemedi: {}", target, e)).with_span(call.span)
        })?;
        if let Some(p) = prev {
            std::env::set_var("OLDPWD", p.display().to_string());
        }
        record_z_dir(std::path::Path::new(&target));
        Ok(PipelineData::Value(Value::String(target)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_best_match_prefers_highest_score() {
        let entries = vec![
            ("/home/u/projects/old-app".to_string(), 2),
            ("/home/u/work/my-app".to_string(), 9),
            ("/tmp/other".to_string(), 5),
        ];
        assert_eq!(best_z_match(&entries, "app"), Some("/home/u/work/my-app".to_string()));
        assert_eq!(best_z_match(&entries, "missing"), None);
    }
}
