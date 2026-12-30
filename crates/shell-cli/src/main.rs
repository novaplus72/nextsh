use shell_config::{ShellConfig, Theme};
use shell_core::{execute, BackgroundJob, ExecutionContext};
use shell_terminal::{build_editor, suggest_similar_command, NextshPrompt, Signal};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command as ProcessCommand, Stdio};
use std::time::Instant;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_SCRIPT_BYTES: u64 = 2 * 1024 * 1024;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() >= 2 && (args[1] == "--version" || args[1] == "-v") {
        println!("nextsh v{}", VERSION);
        return;
    }
    if args.len() >= 2 && (args[1] == "--help" || args[1] == "-h") {
        println!("nextsh v{} — Modern Rust tabanlı Unix shell", VERSION);
        println!("Kullanım:");
        println!("  nextsh                Etkileşimli shell'i başlatır");
        println!("  nextsh -c <komut>     Tek bir komut çalıştırır");
        println!("  nextsh <betik.nsh>    Betik dosyasını çalıştırır");
        println!("  nextsh --version      Sürüm bilgisini gösterir");
        println!("  nextsh --help         Bu yardım ekranını gösterir");
        return;
    }

    let mut ctx = ExecutionContext::new();
    shell_builtins::register_all(&mut ctx);
    shell_editor::register(&mut ctx);
    shell_pkg::register(&mut ctx);

    let plugin_count = default_plugins_dir()
        .map(|d| shell_plugins::load_plugins_from_dir(&mut ctx, &d).len())
        .unwrap_or(0);

    let cfg = shell_config::load_config();
    let theme = Theme::load(&cfg.theme);
    if let Err(err) = shell_config::apply_config(&mut ctx, &cfg) {
        eprintln!("{}", err);
    }

    if args.len() >= 3 && args[1] == "-c" {
        let cmd = args[2..].join(" ");
        run_source(&mut ctx, &cmd);
        std::process::exit(ctx.last_exit_code);
    }

    if args.len() >= 2 && !args[1].starts_with('-') {
        let script_path = &args[1];
        let meta = match fs::metadata(script_path) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("Betik açılamadı `{}`: {}", script_path, e);
                std::process::exit(1);
            }
        };
        if !meta.is_file() || meta.len() > MAX_SCRIPT_BYTES {
            eprintln!("Betik geçersiz veya 2 MiB sınırını aşıyor: `{}`", script_path);
            std::process::exit(1);
        }
        match fs::read_to_string(script_path) {
            Ok(content) => {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    run_source(&mut ctx, trimmed);
                    if ctx.should_exit {
                        break;
                    }
                }
            }
            Err(e) => {
                eprintln!("Betik okunamadı `{}`: {}", script_path, e);
                std::process::exit(1);
            }
        }
        std::process::exit(ctx.last_exit_code);
    }

    run_repl(&mut ctx, &cfg, &theme, plugin_count);
    std::process::exit(ctx.last_exit_code);
}

fn default_plugins_dir() -> Option<PathBuf> {
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("nextsh").join("plugins"))
}

fn current_git_branch_short() -> Option<String> {
    let head = fs::read_to_string(".git/HEAD").ok()?;
    let trimmed = head.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(branch.to_string())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_string())
    } else {
        None
    }
}

fn print_banner(theme: &str, profile: &str, cmd_count: usize, plugin_count: usize) {
    let branch_part = current_git_branch_short()
        .map(|b| format!(" · git: {}", b))
        .unwrap_or_default();
    let plain_line1 = format!(
        "nextsh v{}  tema: {} · profil: {} · {} komut · {} eklenti{}",
        VERSION, theme, profile, cmd_count, plugin_count, branch_part
    );
    let plain_line2 = "Tab tamamlama · → öneri · Ctrl+R geçmiş · edit · git summary · help";
    let inner_width = plain_line1.chars().count().max(plain_line2.chars().count()) + 2;
    let border = "─".repeat(inner_width);
    let pad1 = " ".repeat(inner_width.saturating_sub(plain_line1.chars().count() + 1));
    let pad2 = " ".repeat(inner_width.saturating_sub(plain_line2.chars().count() + 1));

    println!("\x1b[90m╭{}╮\x1b[0m", border);
    println!(
        "\x1b[90m│\x1b[0m \x1b[1;36mnextsh v{}\x1b[0m  tema: \x1b[33m{}\x1b[0m · profil: \x1b[32m{}\x1b[0m · {} komut · {} eklenti\x1b[35m{}\x1b[0m{}\x1b[90m│\x1b[0m",
        VERSION, theme, profile, cmd_count, plugin_count, branch_part, pad1
    );
    println!(
        "\x1b[90m│\x1b[0m \x1b[90mTab\x1b[0m tamamlama · \x1b[90m→\x1b[0m öneri · \x1b[90mCtrl+R\x1b[0m geçmiş · \x1b[90medit\x1b[0m · \x1b[90mgit summary\x1b[0m · \x1b[90mhelp\x1b[0m{}\x1b[90m│\x1b[0m",
        pad2
    );
    println!("\x1b[90m╰{}╯\x1b[0m", border);
}

fn run_source(ctx: &mut ExecutionContext, raw: &str) {
    let source = raw.trim();
    if source.is_empty() {
        return;
    }

    // Minimal `try { ... } catch { ... }` support
    if let Some(rest) = source.strip_prefix("try {") {
        if let Some((try_body, after_try)) = rest.split_once("} catch {") {
            if let Some(catch_body) = after_try.strip_suffix('}') {
                let prev_code = ctx.last_exit_code;
                run_single_or_chain(ctx, try_body.trim());
                if ctx.last_exit_code != 0 {
                    ctx.last_exit_code = prev_code;
                    run_single_or_chain(ctx, catch_body.trim());
                }
                return;
            }
        }
    }

    // Trailing `&` background job
    if let Some(bg_cmd) = source.strip_suffix('&') {
        let bg_trimmed = bg_cmd.trim();
        if !bg_trimmed.is_empty() && !bg_trimmed.ends_with('&') {
            spawn_background_job(ctx, bg_trimmed);
            return;
        }
    }

    run_single_or_chain(ctx, source);
}

fn run_single_or_chain(ctx: &mut ExecutionContext, source: &str) {
    let segments = split_chain_ops(source);
    if segments.len() == 1 {
        run_with_redirects(ctx, source);
        return;
    }
    for (i, (op, cmd)) in segments.iter().enumerate() {
        let should_run = match op {
            ChainOp::Start => true,
            ChainOp::And => ctx.last_exit_code == 0,
            ChainOp::Or => ctx.last_exit_code != 0,
        };
        if should_run {
            run_with_redirects(ctx, cmd.trim());
        }
        if ctx.should_exit && i + 1 < segments.len() {
            break;
        }
    }
}

#[derive(Clone, Copy)]
enum ChainOp {
    Start,
    And,
    Or,
}

fn split_chain_ops(input: &str) -> Vec<(ChainOp, String)> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut op = ChainOp::Start;
    let mut in_single = false;
    let mut in_double = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' && !in_double {
            in_single = !in_single;
            cur.push(ch);
            i += 1;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            cur.push(ch);
            i += 1;
            continue;
        }
        if !in_single && !in_double && i + 1 < chars.len() {
            if ch == '&' && chars[i + 1] == '&' {
                parts.push((op, cur.trim().to_string()));
                cur.clear();
                op = ChainOp::And;
                i += 2;
                continue;
            }
            if ch == '|' && chars[i + 1] == '|' {
                parts.push((op, cur.trim().to_string()));
                cur.clear();
                op = ChainOp::Or;
                i += 2;
                continue;
            }
        }
        cur.push(ch);
        i += 1;
    }
    if !cur.trim().is_empty() {
        parts.push((op, cur.trim().to_string()));
    }
    parts
}

#[derive(Debug, Default, PartialEq, Eq)]
struct RedirectSpec {
    cmd: String,
    stdout_path: Option<String>,
    stdout_append: bool,
    stderr_path: Option<String>,
    stderr_append: bool,
    merge_stderr_to_stdout: bool,
}

fn expand_command_substitutions(ctx: &mut ExecutionContext, input: &str, depth: usize) -> String {
    if depth >= 4 || !input.contains("$(") {
        return input.to_string();
    }
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut in_single = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' {
            in_single = !in_single;
            out.push(ch);
            i += 1;
            continue;
        }
        if !in_single && ch == '$' && i + 1 < chars.len() && chars[i + 1] == '(' {
            let mut paren = 1usize;
            let mut j = i + 2;
            let mut inner_single = false;
            let mut inner_double = false;
            while j < chars.len() && paren > 0 {
                let c = chars[j];
                if c == '\'' && !inner_double {
                    inner_single = !inner_single;
                } else if c == '"' && !inner_single {
                    inner_double = !inner_double;
                } else if !inner_single && !inner_double {
                    if c == '(' {
                        paren += 1;
                    } else if c == ')' {
                        paren -= 1;
                    }
                }
                j += 1;
            }
            if paren == 0 {
                let inner: String = chars[i + 2..j - 1].iter().collect();
                let expanded_inner = expand_command_substitutions(ctx, inner.trim(), depth + 1);
                let prev_capture = ctx.capture_external_stdout;
                ctx.capture_external_stdout = true;
                let res = execute(ctx, &expanded_inner);
                ctx.capture_external_stdout = prev_capture;
                if let Ok(data) = res {
                    out.push_str(data.into_value().to_plain_string().trim_end_matches(&['\r', '\n'][..]));
                }
                i = j;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn write_redirect_file(path: &str, text: &str, append: bool) -> std::io::Result<()> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(path)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            if !text.is_empty() && !text.ends_with('\n') {
                f.write_all(b"\n")?;
            }
            Ok(())
        })
}

fn run_with_redirects(ctx: &mut ExecutionContext, source: &str) {
    let expanded = expand_command_substitutions(ctx, source, 0);
    let spec = parse_redirects(&expanded);
    match execute(ctx, &spec.cmd) {
        Ok(data) => {
            let out = data.render_terminal();
            if let Some(path) = spec.stdout_path {
                if let Err(e) = write_redirect_file(&path, &out, spec.stdout_append) {
                    eprintln!("Yönlendirme hatası `{}`: {}", path, e);
                    ctx.last_exit_code = 1;
                }
            } else if !out.is_empty() {
                println!("{}", out);
            }
        }
        Err(err) => {
            ctx.last_exit_code = 1;
            let rendered = err.render(Some(&spec.cmd));
            if let Some(path) = spec.stderr_path {
                if let Err(e) = write_redirect_file(&path, &rendered, spec.stderr_append) {
                    eprintln!("Hata yönlendirme başarısız `{}`: {}", path, e);
                }
            } else if spec.merge_stderr_to_stdout {
                if let Some(path) = spec.stdout_path {
                    if let Err(e) = write_redirect_file(&path, &rendered, spec.stdout_append) {
                        eprintln!("Yönlendirme hatası `{}`: {}", path, e);
                    }
                } else {
                    println!("{}", rendered);
                }
            } else {
                eprintln!("{}", rendered);
            }
            if err.code == "CMD_NOT_FOUND" {
                if let Some(first_word) = spec.cmd.split_whitespace().next() {
                    let known = ctx.command_names();
                    if let Some(suggestion) = suggest_similar_command(first_word, &known) {
                        eprintln!("  \x1b[33m→ bunu mu demek istediniz:\x1b[0m `{}`?", suggestion);
                    }
                }
            }
        }
    }
}

fn strip_quotes(s: &str) -> String {
    s.strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')))
        .unwrap_or(s)
        .to_string()
}

fn parse_redirects(input: &str) -> RedirectSpec {
    let mut spec = RedirectSpec {
        cmd: input.to_string(),
        ..RedirectSpec::default()
    };

    // Detect trailing `2>&1`
    let mut working = input.trim().to_string();
    if let Some(before) = working.strip_suffix("2>&1") {
        spec.merge_stderr_to_stdout = true;
        working = before.trim_end().to_string();
    }

    let chars: Vec<char> = working.chars().collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && in_double && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double && ch == '>' {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let next = chars.get(i + 1).copied();
            if next == Some('=') || prev == Some('-') || prev == Some('=') {
                i += 1;
                continue;
            }
            let is_stderr = prev == Some('2')
                && (i == 1 || chars[i - 2].is_whitespace());
            let append = next == Some('>');
            let cmd_end = if is_stderr { i - 1 } else { i };
            let cmd = chars[..cmd_end].iter().collect::<String>().trim().to_string();
            let last_stage = cmd.rsplit('|').next().unwrap_or(&cmd).trim_start();
            if !is_stderr
                && (last_stage.starts_with("where ")
                    || last_stage.starts_with("if ")
                    || last_stage.starts_with("while "))
            {
                i += if append { 2 } else { 1 };
                continue;
            }
            let target_start = if append { i + 2 } else { i + 1 };
            let raw_target = chars[target_start..].iter().collect::<String>().trim().to_string();
            let target = strip_quotes(&raw_target);
            if !target.is_empty() && !target.contains(' ') {
                spec.cmd = cmd;
                if is_stderr {
                    spec.stderr_path = Some(target);
                    spec.stderr_append = append;
                } else {
                    spec.stdout_path = Some(target);
                    spec.stdout_append = append;
                }
                return spec;
            }
        }
        i += 1;
    }
    spec.cmd = working;
    spec
}

fn spawn_background_job(ctx: &mut ExecutionContext, cmd_line: &str) {
    let parts: Vec<&str> = cmd_line.split_whitespace().collect();
    let Some((prog, rest)) = parts.split_first() else {
        return;
    };
    match ProcessCommand::new(prog)
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            let id = ctx.next_job_id;
            ctx.next_job_id += 1;
            println!("[{}] {} (PID {})", id, cmd_line, child.id());
            ctx.jobs.push(BackgroundJob {
                id,
                command: cmd_line.to_string(),
                child,
            });
            ctx.last_exit_code = 0;
        }
        Err(e) => {
            eprintln!("Arka plan işi başlatılamadı `{}`: {}", cmd_line, e);
            ctx.last_exit_code = 1;
        }
    }
}

fn run_repl(ctx: &mut ExecutionContext, cfg: &ShellConfig, theme: &Theme, plugin_count: usize) {
    let mut editor = build_editor(ctx, cfg, theme);
    let mut prompt = NextshPrompt::with_config(cfg.prompt.clone(), theme.clone());

    print_banner(&theme.name, &cfg.profile, ctx.commands.len(), plugin_count);

    loop {
        if ctx.should_exit {
            break;
        }

        match editor.read_line(&prompt) {
            Ok(Signal::Success(buffer)) => {
                if buffer.trim().is_empty() {
                    continue;
                }
                let started = Instant::now();
                run_source(ctx, &buffer);
                let elapsed_ms = started.elapsed().as_millis();
                prompt.update(ctx.last_exit_code, elapsed_ms);
            }
            Ok(Signal::CtrlC(_)) => {
                continue;
            }
            Ok(Signal::CtrlD) => {
                break;
            }
            Ok(_) => {
                continue;
            }
            Err(err) => {
                eprintln!("Terminal hatası: {}", err);
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_ignores_where_and_comparisons() {
        let s1 = parse_redirects("open users.json | where age > 18");
        assert_eq!(s1.cmd, "open users.json | where age > 18");
        assert!(s1.stdout_path.is_none());

        let s2 = parse_redirects("if $a >= 5 { echo ok }");
        assert_eq!(s2.cmd, "if $a >= 5 { echo ok }");
        assert!(s2.stdout_path.is_none());

        let s3 = parse_redirects("echo merhaba >> log.txt");
        assert_eq!(s3.cmd, "echo merhaba");
        assert_eq!(s3.stdout_path.as_deref(), Some("log.txt"));
        assert!(s3.stdout_append);

        let s4 = parse_redirects("badcmd 2> err.log");
        assert_eq!(s4.cmd, "badcmd");
        assert_eq!(s4.stderr_path.as_deref(), Some("err.log"));
        assert!(!s4.stderr_append);

        let s5 = parse_redirects("badcmd > all.log 2>&1");
        assert_eq!(s5.cmd, "badcmd");
        assert_eq!(s5.stdout_path.as_deref(), Some("all.log"));
        assert!(s5.merge_stderr_to_stdout);
    }

    #[test]
    fn expands_command_substitution() {
        let mut ctx = ExecutionContext::new();
        let out = expand_command_substitutions(&mut ctx, "echo merhaba $(echo dunya)", 0);
        assert_eq!(out, "echo merhaba dunya");
        let literal = expand_command_substitutions(&mut ctx, "echo '$(echo x)'", 0);
        assert_eq!(literal, "echo '$(echo x)'");
    }
}
