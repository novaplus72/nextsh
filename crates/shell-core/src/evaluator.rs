use crate::command::EvaluatedCall;
use crate::context::{ExecutionContext, Variable};
use shell_lang::ast::{BinaryOp, CommandCall, Expr, Pipeline, Program, Statement};
use shell_pipeline::{PipelineData, ShellError, Span, Value};
use std::io::Write;
use std::process::{Command as ProcessCommand, Stdio};

const MAX_CALL_DEPTH: usize = 64;

pub fn eval_program(ctx: &mut ExecutionContext, program: &Program) -> Result<PipelineData, ShellError> {
    let mut last = PipelineData::Empty;
    for stmt in &program.statements {
        last = eval_statement(ctx, stmt)?;
        if ctx.should_exit {
            break;
        }
    }
    Ok(last)
}

fn eval_statement(ctx: &mut ExecutionContext, stmt: &Statement) -> Result<PipelineData, ShellError> {
    match stmt {
        Statement::Let { name, mutable, value, span } => {
            let val = eval_expr(ctx, value)?;
            ctx.set_var(name.clone(), val, *mutable, *span)?;
            ctx.last_exit_code = 0;
            Ok(PipelineData::Empty)
        }
        Statement::Alias { name, target, .. } => {
            ctx.set_alias(name.clone(), target.clone());
            ctx.last_exit_code = 0;
            Ok(PipelineData::Empty)
        }
        Statement::Def { name, params, body, .. } => {
            ctx.set_function(name.clone(), params.clone(), body.clone());
            ctx.last_exit_code = 0;
            Ok(PipelineData::Empty)
        }
        Statement::For { var_name, iterable, body, span } => {
            let items = match eval_expr(ctx, iterable)? {
                Value::List(list) => list,
                Value::String(s) => s.lines().map(|l| Value::String(l.to_string())).collect(),
                other => {
                    return Err(ShellError::new(
                        "FOR_TYPE",
                        format!("`for` döngüsü liste veya metin bekler, `{}` bulundu", other.type_name()),
                    )
                    .with_span(*span));
                }
            };
            let prev = ctx.vars.get(var_name).cloned();
            let mut last = PipelineData::Empty;
            for item in items {
                ctx.vars.insert(
                    var_name.clone(),
                    Variable {
                        value: item,
                        mutable: true,
                    },
                );
                last = eval_program(ctx, body)?;
                if ctx.should_exit {
                    break;
                }
            }
            match prev {
                Some(old) => {
                    ctx.vars.insert(var_name.clone(), old);
                }
                None => {
                    ctx.vars.remove(var_name);
                }
            }
            Ok(last)
        }
        Statement::While { condition, body, .. } => {
            let mut last = PipelineData::Empty;
            let mut guard: usize = 0;
            const MAX_ITERATIONS: usize = 100_000;
            while eval_expr(ctx, condition)?.is_truthy() {
                guard += 1;
                if guard > MAX_ITERATIONS {
                    return Err(ShellError::new(
                        "WHILE_LIMIT",
                        "Döngü güvenlik sınırını (100.000 yineleme) aştı",
                    ));
                }
                last = eval_program(ctx, body)?;
                if ctx.should_exit {
                    break;
                }
            }
            Ok(last)
        }
        Statement::Pipeline(pipe) => eval_pipeline(ctx, pipe),
    }
}

fn eval_pipeline(ctx: &mut ExecutionContext, pipe: &Pipeline) -> Result<PipelineData, ShellError> {
    let mut current = PipelineData::Empty;
    let total = pipe.stages.len();

    for (idx, stage) in pipe.stages.iter().enumerate() {
        let is_last = idx + 1 == total;
        current = eval_command_call(ctx, stage, current, is_last)?;
        if ctx.should_exit {
            break;
        }
    }
    Ok(current)
}

fn eval_command_call(
    ctx: &mut ExecutionContext,
    call: &CommandCall,
    input: PipelineData,
    is_last_stage: bool,
) -> Result<PipelineData, ShellError> {
    if matches!(&call.name, Expr::If { .. }) {
        let val = eval_expr(ctx, &call.name)?;
        return Ok(PipelineData::Value(val));
    }

    let mut cmd_name = match &call.name {
        Expr::Word(w, _) | Expr::LiteralString(w, _) => w.clone(),
        other => {
            let val = eval_expr(ctx, other)?;
            return Ok(PipelineData::Value(val));
        }
    };

    let mut args = Vec::with_capacity(call.args.len());
    for arg_expr in &call.args {
        if let Expr::Word(pattern, _) = arg_expr {
            if pattern.contains('*') || pattern.contains('?') {
                let matches = expand_glob(pattern);
                if !matches.is_empty() {
                    for m in matches {
                        args.push(Value::String(m));
                    }
                    continue;
                }
            }
        }
        args.push(eval_expr(ctx, arg_expr)?);
    }

    // Expand alias once (prevents infinite alias loops).
    if let Some(expansion) = ctx.aliases.get(&cmd_name).cloned() {
        if let Some((real_cmd, extra_args)) = expansion.split_first() {
            cmd_name = real_cmd.clone();
            let mut merged: Vec<Value> = extra_args.iter().cloned().map(Value::String).collect();
            merged.extend(args);
            args = merged;
        }
    }

    // User-defined function (`def`) with recursion depth guard.
    if let Some(func) = ctx.functions.get(&cmd_name).cloned() {
        if ctx.call_depth >= MAX_CALL_DEPTH {
            return Err(ShellError::new(
                "RECURSION_LIMIT",
                format!("Maksimum fonksiyon çağrı derinliği ({}) aşıldı", MAX_CALL_DEPTH),
            )
            .with_span(call.span));
        }
        ctx.call_depth += 1;
        let mut saved: Vec<(String, Option<Variable>)> = Vec::new();
        for (idx, param) in func.params.iter().enumerate() {
            saved.push((param.clone(), ctx.vars.get(param).cloned()));
            let val = args.get(idx).cloned().unwrap_or(Value::Nothing);
            ctx.vars.insert(
                param.clone(),
                Variable {
                    value: val,
                    mutable: true,
                },
            );
        }
        let result = eval_program(ctx, &func.body);
        for (param, prev) in saved {
            match prev {
                Some(v) => {
                    ctx.vars.insert(param, v);
                }
                None => {
                    ctx.vars.remove(&param);
                }
            }
        }
        ctx.call_depth = ctx.call_depth.saturating_sub(1);
        return result;
    }

    if let Some(cmd) = ctx.commands.get(&cmd_name).cloned() {
        let eval_call = EvaluatedCall {
            name: cmd_name,
            args,
            span: call.span,
        };
        let result = cmd.run(ctx, &eval_call, input)?;
        if !ctx.should_exit {
            ctx.last_exit_code = 0;
        }
        return Ok(result);
    }

    let capture = !is_last_stage || ctx.capture_external_stdout;
    run_external(ctx, &cmd_name, &args, input, capture, call.span)
}

fn run_external(
    ctx: &mut ExecutionContext,
    program: &str,
    args: &[Value],
    input: PipelineData,
    capture_stdout: bool,
    span: Span,
) -> Result<PipelineData, ShellError> {
    let mut cmd = ProcessCommand::new(program);
    for arg in args {
        cmd.arg(arg.to_plain_string());
    }

    let has_input = !input.is_empty();
    if has_input {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::inherit());
    }

    if capture_stdout {
        cmd.stdout(Stdio::piped());
    } else {
        cmd.stdout(Stdio::inherit());
    }
    cmd.stderr(Stdio::inherit());

    let mut child = cmd.spawn().map_err(|e| {
        ctx.last_exit_code = 127;
        ShellError::new("CMD_NOT_FOUND", format!("Komut çalıştırılamadı `{}`: {}", program, e))
            .with_span(span)
            .with_help("Komutun PATH üzerinde olduğunu veya yerleşik komut listesini (`help`) kontrol edin.")
    })?;

    if has_input {
        if let Some(mut stdin) = child.stdin.take() {
            let bytes = input.into_bytes();
            let _ = stdin.write_all(&bytes);
        }
    }

    let output = child.wait_with_output().map_err(|e| {
        ctx.last_exit_code = 1;
        ShellError::new("CMD_WAIT_FAILED", format!("Komut beklenirken hata `{}`: {}", program, e))
            .with_span(span)
    })?;

    ctx.last_exit_code = output.status.code().unwrap_or(1);

    if capture_stdout {
        Ok(PipelineData::ByteStream(output.stdout))
    } else {
        Ok(PipelineData::Empty)
    }
}

pub fn eval_expr(ctx: &mut ExecutionContext, expr: &Expr) -> Result<Value, ShellError> {
    match expr {
        Expr::LiteralString(s, _) => Ok(Value::String(interpolate_string(ctx, s))),
        Expr::Word(s, _) => Ok(Value::String(s.clone())),
        Expr::Int(n, _) => Ok(Value::Int(*n)),
        Expr::Float(f, _) => Ok(Value::Float(*f)),
        Expr::Bool(b, _) => Ok(Value::Bool(*b)),
        Expr::Null(_) => Ok(Value::Nothing),
        Expr::Var(name, span) => ctx.get_var(name).map_err(|e| e.with_span(*span)),
        Expr::List(items, _) => {
            let mut vals = Vec::with_capacity(items.len());
            for item in items {
                vals.push(eval_expr(ctx, item)?);
            }
            Ok(Value::List(vals))
        }
        Expr::Block(prog, _) => Ok(eval_program(ctx, prog)?.into_value()),
        Expr::If { condition, then_block, else_block, .. } => {
            let cond = eval_expr(ctx, condition)?;
            if cond.is_truthy() {
                Ok(eval_program(ctx, then_block)?.into_value())
            } else if let Some(else_blk) = else_block {
                Ok(eval_program(ctx, else_blk)?.into_value())
            } else {
                Ok(Value::Nothing)
            }
        }
        Expr::Binary { left, op, right, span } => {
            let l = eval_expr(ctx, left)?;
            let r = eval_expr(ctx, right)?;
            eval_binary(l, *op, r, *span)
        }
    }
}

fn eval_binary(left: Value, op: BinaryOp, right: Value, span: Span) -> Result<Value, ShellError> {
    match (left, op, right) {
        (Value::Int(a), BinaryOp::Add, Value::Int(b)) => Ok(Value::Int(a + b)),
        (Value::Int(a), BinaryOp::Sub, Value::Int(b)) => Ok(Value::Int(a - b)),
        (Value::Int(a), BinaryOp::Mul, Value::Int(b)) => Ok(Value::Int(a * b)),
        (Value::Int(a), BinaryOp::Div, Value::Int(b)) => {
            if b == 0 {
                Err(ShellError::new("EVAL_DIV_ZERO", "Sıfıra bölme hatası").with_span(span))
            } else {
                Ok(Value::Int(a / b))
            }
        }
        (Value::Float(a), BinaryOp::Add, Value::Float(b)) => Ok(Value::Float(a + b)),
        (Value::Float(a), BinaryOp::Sub, Value::Float(b)) => Ok(Value::Float(a - b)),
        (Value::Float(a), BinaryOp::Mul, Value::Float(b)) => Ok(Value::Float(a * b)),
        (Value::Float(a), BinaryOp::Div, Value::Float(b)) => Ok(Value::Float(a / b)),
        (Value::String(a), BinaryOp::Add, Value::String(b)) => Ok(Value::String(a + &b)),
        (a, BinaryOp::Eq, b) => Ok(Value::Bool(a == b)),
        (a, BinaryOp::NotEq, b) => Ok(Value::Bool(a != b)),
        (Value::Int(a), BinaryOp::Lt, Value::Int(b)) => Ok(Value::Bool(a < b)),
        (Value::Int(a), BinaryOp::LtEq, Value::Int(b)) => Ok(Value::Bool(a <= b)),
        (Value::Int(a), BinaryOp::Gt, Value::Int(b)) => Ok(Value::Bool(a > b)),
        (Value::Int(a), BinaryOp::GtEq, Value::Int(b)) => Ok(Value::Bool(a >= b)),
        (Value::Float(a), BinaryOp::Lt, Value::Float(b)) => Ok(Value::Bool(a < b)),
        (Value::Float(a), BinaryOp::LtEq, Value::Float(b)) => Ok(Value::Bool(a <= b)),
        (Value::Float(a), BinaryOp::Gt, Value::Float(b)) => Ok(Value::Bool(a > b)),
        (Value::Float(a), BinaryOp::GtEq, Value::Float(b)) => Ok(Value::Bool(a >= b)),
        (a, op, b) => Err(ShellError::new(
            "EVAL_TYPE_MISMATCH",
            format!("`{}` ve `{}` türleri üzerinde `{:?}` işlemi desteklenmiyor", a.type_name(), b.type_name(), op),
        )
        .with_span(span)),
    }
}

fn interpolate_string(ctx: &ExecutionContext, input: &str) -> String {
    if !input.contains('$') {
        return input.to_string();
    }
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            if chars[i + 1] == '{' {
                if let Some(end) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let name: String = chars[i + 2..i + 2 + end].iter().collect();
                    if let Ok(val) = ctx.get_var(&name) {
                        out.push_str(&val.to_plain_string());
                        i = i + 2 + end + 1;
                        continue;
                    }
                }
            } else if chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_' {
                let start = i + 1;
                let mut end = start;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_' || chars[end] == '.') {
                    end += 1;
                }
                let name: String = chars[start..end].iter().collect();
                if let Ok(val) = ctx.get_var(&name) {
                    out.push_str(&val.to_plain_string());
                    i = end;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn expand_glob(pattern: &str) -> Vec<String> {
    let path = std::path::Path::new(pattern);
    let (dir, file_pat) = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => (
            p,
            path.file_name().and_then(|n| n.to_str()).unwrap_or(pattern),
        ),
        _ => (std::path::Path::new("."), pattern),
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut matches = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !file_pat.starts_with('.') && name.starts_with('.') {
            continue;
        }
        if glob_match(file_pat, &name) {
            let full = if dir == std::path::Path::new(".") {
                name
            } else {
                dir.join(name).display().to_string()
            };
            matches.push(full);
        }
    }
    matches.sort();
    matches
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut match_i) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            match_i = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            match_i += 1;
            ti = match_i;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}
