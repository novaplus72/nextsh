use shell_core::{Command, CompletionSpec, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::process::Command as ProcessCommand;
use std::sync::Arc;

const BLOCKED_GIT_FLAGS: &[&str] = &[
    "--upload-pack",
    "--receive-pack",
    "--exec",
    "--ext-diff",
];

pub fn register(ctx: &mut ExecutionContext) {
    ctx.register_command(Arc::new(GitCmd));
}

struct GitCmd;
impl Command for GitCmd {
    fn name(&self) -> &str {
        "git"
    }
    fn description(&self) -> &str {
        "Yapılandırılmış Git arayüzü (status/log/branch/stash/remote/tag/summary/contributors; --external ile ham git)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "git [--external] <status|log|branch|stash|remote|tag|summary|contributors|add|commit|push|pull|clone|diff> [...]".to_string(),
            flags: vec!["--external".to_string()],
            accepts_pipeline_input: false,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "status".to_string(), description: "Depo durumu (tablo)".to_string() },
            CompletionSpec { value: "summary".to_string(), description: "Depo özeti (branch, ahead/behind, değişiklikler)".to_string() },
            CompletionSpec { value: "log".to_string(), description: "Commit geçmişi (tablo, örn: git log 10)".to_string() },
            CompletionSpec { value: "branch".to_string(), description: "Dalları listele (tablo)".to_string() },
            CompletionSpec { value: "stash".to_string(), description: "Stash kayıtları".to_string() },
            CompletionSpec { value: "remote".to_string(), description: "Uzak depolar (tablo)".to_string() },
            CompletionSpec { value: "tag".to_string(), description: "Sürüm etiketleri (tablo)".to_string() },
            CompletionSpec { value: "contributors".to_string(), description: "Katkıda bulunanlar ve commit sayıları".to_string() },
            CompletionSpec { value: "add".to_string(), description: "Dosya ekle".to_string() },
            CompletionSpec { value: "commit".to_string(), description: "Değişiklikleri kaydet".to_string() },
            CompletionSpec { value: "push".to_string(), description: "Uzak depoya gönder".to_string() },
            CompletionSpec { value: "pull".to_string(), description: "Uzak depodan çek".to_string() },
            CompletionSpec { value: "fetch".to_string(), description: "Uzak değişiklikleri al".to_string() },
            CompletionSpec { value: "clone".to_string(), description: "Depoyu klonla".to_string() },
            CompletionSpec { value: "diff".to_string(), description: "Farkları göster".to_string() },
            CompletionSpec { value: "switch".to_string(), description: "Dal değiştir".to_string() },
            CompletionSpec { value: "checkout".to_string(), description: "Dal veya dosya geri yükle".to_string() },
            CompletionSpec { value: "restore".to_string(), description: "Çalışma dosyalarını geri al".to_string() },
            CompletionSpec { value: "merge".to_string(), description: "Dalı birleştir".to_string() },
            CompletionSpec { value: "rebase".to_string(), description: "Commit'leri yeniden temellendir".to_string() },
            CompletionSpec { value: "show".to_string(), description: "Commit detayını göster".to_string() },
            CompletionSpec { value: "reset".to_string(), description: "Stage veya HEAD sıfırla".to_string() },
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
            "summary" if args.len() == 1 => git_summary_record(ctx, call),
            "log" if args.len() == 1 => git_log_table(ctx, 15, call),
            "log" if args.len() == 2 => {
                if let Ok(n) = args[1].parse::<usize>() {
                    git_log_table(ctx, n.clamp(1, 500), call)
                } else {
                    check_blocked_flags(&args, call)?;
                    run_git_passthrough(ctx, &args, call)
                }
            }
            "log" if args.len() == 3 && args[1] == "-n" => {
                if let Ok(n) = args[2].parse::<usize>() {
                    git_log_table(ctx, n.clamp(1, 500), call)
                } else {
                    check_blocked_flags(&args, call)?;
                    run_git_passthrough(ctx, &args, call)
                }
            }
            "branch" if args.len() == 1 => git_branch_table(ctx, call),
            "stash" if args.len() == 1 || (args.len() == 2 && args[1] == "list") => {
                git_stash_table(ctx, call)
            }
            "remote" if args.len() == 1 || (args.len() == 2 && args[1] == "-v") => {
                git_remote_table(ctx, call)
            }
            "tag" if args.len() == 1 => git_tag_table(ctx, call),
            "contributors" if args.len() == 1 => git_contributors_table(ctx, call),
            _ => {
                check_blocked_flags(&args, call)?;
                run_git_passthrough(ctx, &args, call)
            }
        }
    }
}

fn check_blocked_flags(args: &[String], call: &EvaluatedCall) -> Result<(), ShellError> {
    for arg in args {
        if BLOCKED_GIT_FLAGS
            .iter()
            .any(|b| arg == b || arg.starts_with(&format!("{}=", b)))
        {
            return Err(ShellError::new(
                "GIT_BLOCKED_FLAG",
                format!("Güvenlik engeli: `{}` bayrağı yalnızca `git --external` ile kullanılabilir", arg),
            )
            .with_span(call.span));
        }
    }
    Ok(())
}

fn run_git_passthrough(ctx: &mut ExecutionContext, args: &[String], call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let status = ProcessCommand::new("git")
        .args(args)
        .status()
        .map_err(|e| ShellError::new("GIT_EXEC", format!("git çalıştırılamadı: {}", e)).with_span(call.span))?;
    ctx.last_exit_code = status.code().unwrap_or(1);
    Ok(PipelineData::Empty)
}

fn run_git_capture(ctx: &mut ExecutionContext, args: &[&str], err_code: &'static str, call: &EvaluatedCall) -> Result<String, ShellError> {
    let out = ProcessCommand::new("git")
        .args(args)
        .output()
        .map_err(|e| ShellError::new(err_code, format!("git başarısız: {}", e)).with_span(call.span))?;
    ctx.last_exit_code = out.status.code().unwrap_or(1);
    if !out.status.success() {
        return Err(ShellError::new(
            err_code,
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        )
        .with_span(call.span));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run_git_optional(args: &[&str]) -> Option<String> {
    let out = ProcessCommand::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git_status_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let text = run_git_capture(ctx, &["status", "--porcelain=v1"], "GIT_STATUS", call)?;
    let rows = parse_status_porcelain(&text);
    if rows.is_empty() {
        return Ok(PipelineData::Value(Value::String("Çalışma ağacı temiz.".to_string())));
    }
    Ok(PipelineData::Value(Value::List(rows)))
}

fn classify_status(xy: &str) -> &'static str {
    let bytes = xy.as_bytes();
    let x = bytes.first().copied().unwrap_or(b' ');
    let y = bytes.get(1).copied().unwrap_or(b' ');
    if xy == "??" {
        "untracked"
    } else if x == b'U' || y == b'U' || xy == "AA" || xy == "DD" {
        "conflict"
    } else if x == b'R' || y == b'R' {
        "renamed"
    } else if x == b'D' || y == b'D' {
        "deleted"
    } else if x != b' ' && y == b' ' {
        "staged"
    } else {
        "modified"
    }
}

pub fn parse_status_porcelain(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.len() < 4 {
            continue;
        }
        let (Some(raw_xy), Some(file_slice)) = (line.get(..2), line.get(3..)) else {
            continue;
        };
        let code = raw_xy.trim().to_string();
        let state = classify_status(raw_xy).to_string();
        let file = file_slice.to_string();
        let mut rec = BTreeMap::new();
        rec.insert("status".to_string(), Value::String(code));
        rec.insert("state".to_string(), Value::String(state));
        rec.insert("path".to_string(), Value::String(file));
        rows.push(Value::Record(rec));
    }
    rows
}

fn git_summary_record(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let status_raw = run_git_capture(ctx, &["status", "--porcelain=v1"], "GIT_SUMMARY", call)?;
    let branch = run_git_optional(&["branch", "--show-current"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "HEAD".to_string());
    let upstream = run_git_optional(&["rev-parse", "--abbrev-ref", "@{upstream}"])
        .unwrap_or_else(|| "-".to_string());
    let (ahead, behind) = if upstream != "-" {
        run_git_optional(&["rev-list", "--left-right", "--count", "HEAD...@{upstream}"])
            .and_then(|counts| {
                let mut parts = counts.split_whitespace();
                let a = parts.next()?.parse::<i64>().ok()?;
                let b = parts.next()?.parse::<i64>().ok()?;
                Some((a, b))
            })
            .unwrap_or((0, 0))
    } else {
        (0, 0)
    };
    let last_commit = run_git_optional(&["log", "-1", "--pretty=format:%h %s"])
        .unwrap_or_else(|| "-".to_string());

    let mut staged = 0i64;
    let mut modified = 0i64;
    let mut untracked = 0i64;
    for row in parse_status_porcelain(&status_raw) {
        if let Value::Record(map) = row {
            match map.get("state").and_then(|v| match v {
                Value::String(s) => Some(s.as_str()),
                _ => None,
            }) {
                Some("staged") => staged += 1,
                Some("untracked") => untracked += 1,
                _ => modified += 1,
            }
        }
    }

    let mut rec = BTreeMap::new();
    rec.insert("branch".to_string(), Value::String(branch));
    rec.insert("upstream".to_string(), Value::String(upstream));
    rec.insert("ahead".to_string(), Value::Int(ahead));
    rec.insert("behind".to_string(), Value::Int(behind));
    rec.insert("staged".to_string(), Value::Int(staged));
    rec.insert("modified".to_string(), Value::Int(modified));
    rec.insert("untracked".to_string(), Value::Int(untracked));
    rec.insert("last_commit".to_string(), Value::String(last_commit));
    Ok(PipelineData::Value(Value::Record(rec)))
}

fn git_log_table(ctx: &mut ExecutionContext, limit: usize, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let count_flag = format!("-n{}", limit);
    let text = run_git_capture(
        ctx,
        &["log", &count_flag, "--pretty=format:%h%x09%an%x09%ar%x09%s"],
        "GIT_LOG",
        call,
    )?;
    Ok(PipelineData::Value(Value::List(parse_log_tsv(&text))))
}

pub fn parse_log_tsv(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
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
    rows
}

fn git_branch_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let text = run_git_capture(
        ctx,
        &["branch", "--format=%(HEAD)\t%(refname:short)\t%(objectname:short)"],
        "GIT_BRANCH",
        call,
    )?;
    Ok(PipelineData::Value(Value::List(parse_branch_tsv(&text))))
}

pub fn parse_branch_tsv(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(3, '\t').collect();
        if parts.len() == 3 {
            let mut rec = BTreeMap::new();
            rec.insert("active".to_string(), Value::Bool(parts[0].trim() == "*"));
            rec.insert("branch".to_string(), Value::String(parts[1].to_string()));
            rec.insert("commit".to_string(), Value::String(parts[2].to_string()));
            rows.push(Value::Record(rec));
        }
    }
    rows
}

fn git_stash_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let text = run_git_capture(
        ctx,
        &["stash", "list", "--pretty=format:%gd%x09%s"],
        "GIT_STASH",
        call,
    )?;
    let rows = parse_stash_list(&text);
    if rows.is_empty() {
        return Ok(PipelineData::Value(Value::String("Stash boş.".to_string())));
    }
    Ok(PipelineData::Value(Value::List(rows)))
}

pub fn parse_stash_list(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let Some((id, message)) = line.split_once('\t') else {
            continue;
        };
        let mut rec = BTreeMap::new();
        rec.insert("stash".to_string(), Value::String(id.to_string()));
        rec.insert("message".to_string(), Value::String(message.to_string()));
        rows.push(Value::Record(rec));
    }
    rows
}

fn git_remote_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let text = run_git_capture(ctx, &["remote", "-v"], "GIT_REMOTE", call)?;
    let rows = parse_remote_verbose(&text);
    if rows.is_empty() {
        return Ok(PipelineData::Value(Value::String("Tanımlı remote yok.".to_string())));
    }
    Ok(PipelineData::Value(Value::List(rows)))
}

pub fn parse_remote_verbose(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let url = parts.next().unwrap_or("");
        let kind = parts
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '(' || c == ')');
        let mut rec = BTreeMap::new();
        rec.insert("name".to_string(), Value::String(name.to_string()));
        rec.insert("url".to_string(), Value::String(url.to_string()));
        rec.insert("kind".to_string(), Value::String(kind.to_string()));
        rows.push(Value::Record(rec));
    }
    rows
}

fn git_tag_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let text = run_git_capture(
        ctx,
        &[
            "tag",
            "--sort=-creatordate",
            "--format=%(refname:short)\t%(objectname:short)\t%(subject)",
        ],
        "GIT_TAG",
        call,
    )?;
    let rows = parse_tag_tsv(&text);
    if rows.is_empty() {
        return Ok(PipelineData::Value(Value::String("Etiket yok.".to_string())));
    }
    Ok(PipelineData::Value(Value::List(rows)))
}

pub fn parse_tag_tsv(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(3, '\t').collect();
        if parts.is_empty() || parts[0].is_empty() {
            continue;
        }
        let mut rec = BTreeMap::new();
        rec.insert("tag".to_string(), Value::String(parts[0].to_string()));
        rec.insert(
            "commit".to_string(),
            Value::String(parts.get(1).copied().unwrap_or("").to_string()),
        );
        rec.insert(
            "subject".to_string(),
            Value::String(parts.get(2).copied().unwrap_or("").to_string()),
        );
        rows.push(Value::Record(rec));
    }
    rows
}

fn git_contributors_table(ctx: &mut ExecutionContext, call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let text = run_git_capture(ctx, &["shortlog", "-sn", "HEAD"], "GIT_CONTRIBUTORS", call)?;
    Ok(PipelineData::Value(Value::List(parse_contributors(&text))))
}

pub fn parse_contributors(text: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some((count_s, author)) = trimmed.split_once('\t') else {
            continue;
        };
        let commits = count_s.trim().parse::<i64>().unwrap_or(0);
        let mut rec = BTreeMap::new();
        rec.insert("commits".to_string(), Value::Int(commits));
        rec.insert("author".to_string(), Value::String(author.trim().to_string()));
        rows.push(Value::Record(rec));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_with_states() {
        let sample = "M  src/main.rs\n?? notes.txt\n D old.rs\n";
        let rows = parse_status_porcelain(sample);
        assert_eq!(rows.len(), 3);
        if let Value::Record(m) = &rows[0] {
            assert_eq!(m.get("state"), Some(&Value::String("staged".to_string())));
            assert_eq!(m.get("path"), Some(&Value::String("src/main.rs".to_string())));
        } else {
            panic!("expected record");
        }
        if let Value::Record(m) = &rows[1] {
            assert_eq!(m.get("state"), Some(&Value::String("untracked".to_string())));
        } else {
            panic!("expected record");
        }
        if let Value::Record(m) = &rows[2] {
            assert_eq!(m.get("state"), Some(&Value::String("deleted".to_string())));
        } else {
            panic!("expected record");
        }
    }

    #[test]
    fn parses_stash_remote_tag_and_contributors() {
        let stashes = parse_stash_list("stash@{0}\tWIP on main: fix\n");
        assert_eq!(stashes.len(), 1);

        let remotes = parse_remote_verbose("origin\tgit@github.com:u/r.git (fetch)\n");
        assert_eq!(remotes.len(), 1);
        if let Value::Record(m) = &remotes[0] {
            assert_eq!(m.get("kind"), Some(&Value::String("fetch".to_string())));
        } else {
            panic!("expected record");
        }

        let tags = parse_tag_tsv("v0.8.0\tabc1234\tRelease 0.8\n");
        assert_eq!(tags.len(), 1);

        let contribs = parse_contributors("   42\tAda Lovelace\n    7\tLinus\n");
        assert_eq!(contribs.len(), 2);
        if let Value::Record(m) = &contribs[0] {
            assert_eq!(m.get("commits"), Some(&Value::Int(42)));
        } else {
            panic!("expected record");
        }
    }
}
