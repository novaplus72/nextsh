use shell_core::{Command, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::path::{Component, Path};
use std::process::Command as ProcessCommand;
use std::sync::Arc;

pub fn register(ctx: &mut ExecutionContext) {
    let cmds: Vec<Arc<dyn Command>> = vec![
        Arc::new(ZipCmd),
        Arc::new(UnzipCmd),
        Arc::new(TarCmd),
    ];
    for cmd in cmds {
        ctx.register_command(cmd);
    }
}

fn validate_archive_entries(archive: &str) -> Result<(), String> {
    let out = ProcessCommand::new("unzip")
        .args(["-Z1", "--", archive])
        .output()
        .map_err(|e| format!("Arşiv içeriği denetlenemedi: {}", e))?;
    if !out.status.success() {
        return Err("Arşiv içeriği okunamadı veya geçersiz .zip dosyası".to_string());
    }
    let listing = String::from_utf8_lossy(&out.stdout);
    for entry in listing.lines() {
        if entry.is_empty() {
            continue;
        }
        let p = Path::new(entry);
        if p.is_absolute()
            || entry.starts_with('/')
            || entry.starts_with('\\')
            || p.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err(format!("Güvenlik engeli (Zip Slip): güvensiz arşiv yolu `{}`", entry));
        }
    }
    Ok(())
}

struct ZipCmd;
impl Command for ZipCmd {
    fn name(&self) -> &str {
        "zip"
    }
    fn description(&self) -> &str {
        "Dosya veya dizinleri .zip arşivine paketler"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "zip <arşiv.zip> <hedefler...>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let args: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        if args.len() < 2 {
            return Err(ShellError::new("ZIP_ARGS", "Kullanım: `zip <arşiv.zip> <dosya_veya_dizin...>`").with_span(call.span));
        }
        let status = ProcessCommand::new("zip")
            .args(["-r", "--"])
            .args(&args)
            .status()
            .map_err(|e| ShellError::new("ZIP_EXEC", format!("zip çalıştırılamadı: {}", e)).with_span(call.span))?;
        ctx.last_exit_code = status.code().unwrap_or(1);
        Ok(PipelineData::Empty)
    }
}

struct UnzipCmd;
impl Command for UnzipCmd {
    fn name(&self) -> &str {
        "unzip"
    }
    fn description(&self) -> &str {
        ".zip arşivini güvenli biçimde açar (Zip Slip korumalı)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "unzip <arşiv.zip> [hedef_dizin]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let archive = call.arg_string(0).ok_or_else(|| {
            ShellError::new("UNZIP_ARGS", "Kullanım: `unzip <arşiv.zip> [hedef_dizin]`").with_span(call.span)
        })?;
        validate_archive_entries(&archive)
            .map_err(|msg| ShellError::new("UNZIP_UNSAFE", msg).with_span(call.span))?;
        let mut cmd = ProcessCommand::new("unzip");
        if let Some(dest) = call.arg_string(1) {
            cmd.args(["-d", &dest]);
        }
        cmd.args(["--", &archive]);
        let status = cmd
            .status()
            .map_err(|e| ShellError::new("UNZIP_EXEC", format!("unzip çalıştırılamadı: {}", e)).with_span(call.span))?;
        ctx.last_exit_code = status.code().unwrap_or(1);
        Ok(PipelineData::Empty)
    }
}

struct TarCmd;
impl Command for TarCmd {
    fn name(&self) -> &str {
        "tar"
    }
    fn description(&self) -> &str {
        "tar / tar.gz arşivlerini oluşturur veya açar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "tar <argümanlar...>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let args: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        const BLOCKED_FLAGS: &[&str] = &[
            "--to-command",
            "--checkpoint-action",
            "--rsh-command",
            "--use-compress-program",
        ];
        for arg in &args {
            if BLOCKED_FLAGS.iter().any(|b| arg == b || arg.starts_with(&format!("{}=", b))) {
                return Err(ShellError::new(
                    "TAR_BLOCKED_FLAG",
                    format!("Güvenlik engeli: `{}` bayrağına izin verilmiyor", arg),
                )
                .with_span(call.span));
            }
        }
        let status = ProcessCommand::new("tar")
            .args(&args)
            .status()
            .map_err(|e| ShellError::new("TAR_EXEC", format!("tar çalıştırılamadı: {}", e)).with_span(call.span))?;
        ctx.last_exit_code = status.code().unwrap_or(1);
        Ok(PipelineData::Empty)
    }
}
