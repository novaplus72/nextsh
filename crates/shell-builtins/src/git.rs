use shell_core::{Command, CompletionSpec, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::process::Command as ProcessCommand;
use std::sync::Arc;

pub fn register(ctx: &mut ExecutionContext) {
    ctx.register_command(Arc::new(GitCmd));
}

struct GitCmd;
impl Command for GitCmd {
    fn name(&self) -> &str {
        "git"
    }
    fn description(&self) -> &str {
        "Yerleşik yapılandırılmış Git arayüzü (--external ile doğrudan sistem git'i çağırır)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "git [--external] <clone|status|add|commit|push|pull|branch|log|diff> [...]".to_string(),
            flags: vec!["--external".to_string()],
            accepts_pipeline_input: false,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "status".to_string(), description: "Depo durumu".to_string() },
            CompletionSpec { value: "log".to_string(), description: "Commit geçmişi".to_string() },
            CompletionSpec { value: "branch".to_string(), description: "Dalları listele".to_string() },
            CompletionSpec { value: "add".to_string(), description: "Dosya ekle".to_string() },
            CompletionSpec { value: "commit".to_string(), description: "Değişiklikleri kaydet".to_string() },
            CompletionSpec { value: "push".to_string(), description: "Uzak depoya gönder".to_string() },
            CompletionSpec { value: "pull".to_string(), description: "Uzak depodan çek".to_string() },
            CompletionSpec { value: "clone".to_string(), description: "Depoyu klonla".to_string() },
            CompletionSpec { value: "diff".to_string(), description: "Farkları göster".to_string() },
        ]
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let mut args: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        if args.first().map(String::as_str) == Some("--external") {
            args.remove(0);
            return run_git_passthrough(ctx, &args, call);
        }

        let Some(sub) = args.first().map(String::as_str) else {
            return run_git_passthrough(ctx, &[], call);
        };

        match sub {
            "status" if args.len() == 1 => git_status_table(ctx, call),
            "log" if args.len() == 1 => git_log_table(ctx, 15, call),
            "branch" if args.len() == 1 => git_branch_table(ctx, call),
            _ => {
                const BLOCKED_GIT_FLAGS: &[&str] = &[
                    "--upload-pack",
                    "--receive-pack",
                    "--exec",
                    "--ext-diff",
                ];
                for arg in &args {
                    if BLOCKED_GIT_FLAGS.iter().any(|b| arg == b || arg.starts_with(&format!("{}=", b))) {
                        return Err(ShellError::new(
                            "GIT_BLOCKED_FLAG",
                            format!("Güvenlik engeli: `{}` bayrağı yalnızca `git --external` ile kullanılabilir", arg),
                        )
                        .with_span(call.span));
                    }
                }
                run_git_passthrough(ctx, &args, call)
            }
        }
    }
}

fn run_git_passthrough(ctx: &mut ExecutionContext, args: &[String], call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let status = ProcessCommand::new("git")
        .args(args)
        .status()
        .map_err(|e| ShellError::new("GIT_EXEC", format!("git çalıştırılamadı: {}", e)).with_span(call.span))?;
    ctx.last_exit_code = status.code().unwrap_or(1);
    Ok(PipelineData::Empty)
}

fn git_status_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let out = ProcessCommand::new("git")
        .args(["status", "--porcelain=v1"])
        .output()
        .map_err(|e| ShellError::new("GIT_STATUS", format!("git status başarısız: {}", e)).with_span(call.span))?;
    ctx.last_exit_code = out.status.code().unwrap_or(1);
    if !out.status.success() {
        return Err(ShellError::new("GIT_STATUS", String::from_utf8_lossy(&out.stderr).trim().to_string()).with_span(call.span));
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.len() < 4 {
            continue;
        }
        let code = line[..2].trim().to_string();
        let file = line[3..].to_string();
        let mut rec = BTreeMap::new();
        rec.insert("status".to_string(), Value::String(code));
        rec.insert("path".to_string(), Value::String(file));
        rows.push(Value::Record(rec));
    }
    if rows.is_empty() {
        return Ok(PipelineData::Value(Value::String("Çalışma ağacı temiz.".to_string())));
    }
    Ok(PipelineData::Value(Value::List(rows)))
}

fn git_log_table(ctx: &mut ExecutionContext, limit: usize, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let count_flag = format!("-n{}", limit);
    let out = ProcessCommand::new("git")
        .args(["log", &count_flag, "--pretty=format:%h%x09%an%x09%ar%x09%s"])
        .output()
        .map_err(|e| ShellError::new("GIT_LOG", format!("git log başarısız: {}", e)).with_span(call.span))?;
    ctx.last_exit_code = out.status.code().unwrap_or(1);
    if !out.status.success() {
        return Err(ShellError::new("GIT_LOG", String::from_utf8_lossy(&out.stderr).trim().to_string()).with_span(call.span));
    }

    let mut rows = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        if parts.len() == 4 {
            let mut rec = BTreeMap::new();
            rec.insert("hash".to_string(), Value::String(parts[0].to_string()));
            rec.insert("author".to_string(), Value::String(parts[1].to_string()));
            rec.insert("when".to_string(), Value::String(parts[2].to_string()));
            rec.insert("message".to_string(), Value::String(parts[3].to_string()));
            rows.push(Value::Record(rec));
        }
    }
    Ok(PipelineData::Value(Value::List(rows)))
}

fn git_branch_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let out = ProcessCommand::new("git")
        .args(["branch", "--format=%(HEAD)\t%(refname:short)\t%(objectname:short)"])
        .output()
        .map_err(|e| ShellError::new("GIT_BRANCH", format!("git branch başarısız: {}", e)).with_span(call.span))?;
    ctx.last_exit_code = out.status.code().unwrap_or(1);
    if !out.status.success() {
        return Err(ShellError::new("GIT_BRANCH", String::from_utf8_lossy(&out.stderr).trim().to_string()).with_span(call.span));
    }

    let mut rows = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.splitn(3, '\t').collect();
        if parts.len() == 3 {
            let mut rec = BTreeMap::new();
            rec.insert("active".to_string(), Value::Bool(parts[0].trim() == "*"));
            rec.insert("branch".to_string(), Value::String(parts[1].to_string()));
            rec.insert("commit".to_string(), Value::String(parts[2].to_string()));
            rows.push(Value::Record(rec));
        }
    }
    Ok(PipelineData::Value(Value::List(rows)))
}
