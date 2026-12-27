use shell_core::{Command, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::fs;
use std::process::Command as ProcessCommand;
use std::sync::Arc;

pub fn register(ctx: &mut ExecutionContext) {
    let cmds: Vec<Arc<dyn Command>> = vec![
        Arc::new(SysInfoCmd),
        Arc::new(ProcessesCmd),
        Arc::new(KillCmd),
    ];
    for cmd in cmds {
        ctx.register_command(cmd);
    }
}

struct SysInfoCmd;
impl Command for SysInfoCmd {
    fn name(&self) -> &str {
        "sysinfo"
    }
    fn description(&self) -> &str {
        "Linux sistem bilgilerini (/proc) yapılandırılmış olarak gösterir"
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let mut info = BTreeMap::new();
        info.insert("os".to_string(), Value::String(std::env::consts::OS.to_string()));
        info.insert("arch".to_string(), Value::String(std::env::consts::ARCH.to_string()));

        if let Ok(uptime) = fs::read_to_string("/proc/uptime") {
            if let Some(secs) = uptime.split_whitespace().next() {
                info.insert("uptime_sec".to_string(), Value::String(secs.to_string()));
            }
        }
        if let Ok(loadavg) = fs::read_to_string("/proc/loadavg") {
            let parts: Vec<&str> = loadavg.split_whitespace().take(3).collect();
            info.insert("loadavg".to_string(), Value::String(parts.join(" ")));
        }
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    info.insert("mem_total".to_string(), Value::String(rest.trim().to_string()));
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    info.insert("mem_available".to_string(), Value::String(rest.trim().to_string()));
                }
            }
        }
        if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
            let cores = cpuinfo.lines().filter(|l| l.starts_with("processor")).count();
            info.insert("cpu_cores".to_string(), Value::Int(cores as i64));
        }

        Ok(PipelineData::Value(Value::Record(info)))
    }
}

struct ProcessesCmd;
impl Command for ProcessesCmd {
    fn name(&self) -> &str {
        "processes"
    }
    fn description(&self) -> &str {
        "Çalışan süreçleri PID ve komut bilgisiyle tablo olarak listeler"
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let mut rows = Vec::new();
        let Ok(entries) = fs::read_dir("/proc") else {
            return Err(ShellError::new("PROC_READ", "/proc dizini okunamadı"));
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.parse::<u32>().is_err() {
                continue;
            }
            let pid: i64 = name.parse().unwrap_or(0);
            let comm = fs::read_to_string(entry.path().join("comm"))
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let state = fs::read_to_string(entry.path().join("stat"))
                .ok()
                .and_then(|s| s.rsplit(')').next().and_then(|r| r.split_whitespace().next()).map(String::from))
                .unwrap_or_default();
            let mut rec = BTreeMap::new();
            rec.insert("pid".to_string(), Value::Int(pid));
            rec.insert("state".to_string(), Value::String(state));
            rec.insert("name".to_string(), Value::String(comm));
            rows.push(Value::Record(rec));
        }
        rows.sort_by(|a, b| match (a, b) {
            (Value::Record(ma), Value::Record(mb)) => {
                let pa = match ma.get("pid") { Some(Value::Int(n)) => *n, _ => 0 };
                let pb = match mb.get("pid") { Some(Value::Int(n)) => *n, _ => 0 };
                pa.cmp(&pb)
            }
            _ => std::cmp::Ordering::Equal,
        });
        Ok(PipelineData::Value(Value::List(rows)))
    }
}

struct KillCmd;
impl Command for KillCmd {
    fn name(&self) -> &str {
        "kill"
    }
    fn description(&self) -> &str {
        "Belirtilen PID'e sinyal gönderir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "kill [-SIGNAL] <pid>".to_string(),
            flags: vec!["-TERM".to_string(), "-KILL".to_string(), "-9".to_string()],
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let args: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        if args.is_empty() {
            return Err(ShellError::new("KILL_ARGS", "Kullanım: `kill [-SIGNAL] <pid>`").with_span(call.span));
        }
        const ALLOWED_SIGNALS: &[&str] = &[
            "-TERM", "-KILL", "-INT", "-HUP", "-QUIT", "-USR1", "-USR2", "-STOP", "-CONT",
            "-1", "-2", "-3", "-9", "-15", "-18", "-19",
        ];
        let (signal, pid_args) = if args[0].starts_with('-') {
            if !ALLOWED_SIGNALS.contains(&args[0].as_str()) {
                return Err(ShellError::new(
                    "KILL_SIGNAL",
                    format!("İzin verilmeyen sinyal: `{}`", args[0]),
                )
                .with_span(call.span));
            }
            (Some(args[0].as_str()), &args[1..])
        } else {
            (None, &args[..])
        };
        if pid_args.is_empty() {
            return Err(ShellError::new("KILL_ARGS", "En az bir pozitif PID belirtin").with_span(call.span));
        }
        for pid_s in pid_args {
            let pid = pid_s.parse::<u32>().ok().filter(|&n| n > 0).ok_or_else(|| {
                ShellError::new("KILL_PID", format!("Geçersiz PID: `{}` (pozitif tamsayı olmalı)", pid_s))
                    .with_span(call.span)
            })?;
            let _ = pid;
        }
        let mut cmd = ProcessCommand::new("kill");
        if let Some(sig) = signal {
            cmd.arg(sig);
        }
        cmd.arg("--").args(pid_args);
        let status = cmd
            .status()
            .map_err(|e| ShellError::new("KILL_EXEC", format!("kill çalıştırılamadı: {}", e)).with_span(call.span))?;
        ctx.last_exit_code = status.code().unwrap_or(1);
        Ok(PipelineData::Empty)
    }
}
