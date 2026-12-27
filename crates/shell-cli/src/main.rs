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

fn print_banner(theme: &str, profile: &str, cmd_count: usize, plugin_count: usize) {
    println!("\x1b[90m╭─────────────────────────────────────────────────────────╮\x1b[0m");
    println!(
        "\x1b[90m│\x1b[0m \x1b[1;36mnextsh v{}\x1b[0m  tema: \x1b[33m{}\x1b[0m · profil: \x1b[32m{}\x1b[0m · {} komut · {} eklenti",
        VERSION, theme, profile, cmd_count, plugin_count
    );
    println!(
        "\x1b[90m│\x1b[0m \x1b[90mTab\x1b[0m tamamlama · \x1b[90m→\x1b[0m öneri · \x1b[90mCtrl+R\x1b[0m geçmiş · \x1b[90medit\x1b[0m editör · \x1b[90mhelp\x1b[0m yardım"
    );
    println!("\x1b[90m╰─────────────────────────────────────────────────────────╯\x1b[0m");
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

fn run_with_redirects(ctx: &mut ExecutionContext, source: &str) {
    let (cmd_part, out_path, append) = parse_stdout_redirect(source);
    match execute(ctx, &cmd_part) {
        Ok(data) => {
            let out = data.render_terminal();
            if let Some(path) = out_path {
                let res = OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(append)
                    .truncate(!append)
                    .open(&path)
                    .and_then(|mut f| {
                        f.write_all(out.as_bytes())?;
                        if !out.is_empty() && !out.ends_with('\n') {
                            f.write_all(b"\n")?;
                        }
                        Ok(())
                    });
                if let Err(e) = res {
                    eprintln!("Yönlendirme hatası `{}`: {}", path, e);
                    ctx.last_exit_code = 1;
                }
            } else if !out.is_empty() {
                println!("{}", out);
            }
        }
        Err(err) => {
            ctx.last_exit_code = 1;
            eprintln!("{}", err.render(Some(&cmd_part)));
            if err.code == "CMD_NOT_FOUND" {
                if let Some(first_word) = cmd_part.split_whitespace().next() {
                    let known = ctx.command_names();
                    if let Some(suggestion) = suggest_similar_command(first_word, &known) {
                        eprintln!("  \x1b[33m→ bunu mu demek istediniz:\x1b[0m `{}`?", suggestion);
                    }
                }
            }
        }
    }
}

fn parse_stdout_redirect(input: &str) -> (String, Option<String>, bool) {
    let chars: Vec<char> = input.chars().collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double && ch == '>' {
            let append = i + 1 < chars.len() && chars[i + 1] == '>';
            let cmd = chars[..i].iter().collect::<String>().trim().to_string();
            let target_start = if append { i + 2 } else { i + 1 };
            let target = chars[target_start..].iter().collect::<String>().trim().to_string();
            if !target.is_empty() {
                return (cmd, Some(target), append);
            }
        }
        i += 1;
    }
    (input.to_string(), None, false)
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
