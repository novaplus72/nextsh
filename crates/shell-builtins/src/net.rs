use shell_core::{Command, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::fs;
use std::net::ToSocketAddrs;
use std::process::Command as ProcessCommand;
use std::sync::Arc;

pub fn register(ctx: &mut ExecutionContext) {
    let cmds: Vec<Arc<dyn Command>> = vec![
        Arc::new(NetCmd),
        Arc::new(PingCmd),
        Arc::new(DnsCmd),
    ];
    for cmd in cmds {
        ctx.register_command(cmd);
    }
}

struct NetCmd;
impl Command for NetCmd {
    fn name(&self) -> &str {
        "net"
    }
    fn description(&self) -> &str {
        "Ağ arayüzlerinin trafik istatistiklerini (/proc/net/dev) tablo olarak gösterir"
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let content = fs::read_to_string("/proc/net/dev")
            .map_err(|e| ShellError::new("NET_READ", format!("/proc/net/dev okunamadı: {}", e)))?;
        let mut rows = Vec::new();
        for line in content.lines().skip(2) {
            let Some((iface, stats)) = line.split_once(':') else {
                continue;
            };
            let cols: Vec<&str> = stats.split_whitespace().collect();
            if cols.len() >= 9 {
                let mut rec = BTreeMap::new();
                rec.insert("interface".to_string(), Value::String(iface.trim().to_string()));
                rec.insert("rx_bytes".to_string(), Value::Int(cols[0].parse().unwrap_or(0)));
                rec.insert("tx_bytes".to_string(), Value::Int(cols[8].parse().unwrap_or(0)));
                rows.push(Value::Record(rec));
            }
        }
        Ok(PipelineData::Value(Value::List(rows)))
    }
}

struct PingCmd;
impl Command for PingCmd {
    fn name(&self) -> &str {
        "ping"
    }
    fn description(&self) -> &str {
        "Belirtilen ana makineye ICMP ping gönderir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "ping <host> [paket_sayısı]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let host = call.arg_string(0).ok_or_else(|| {
            ShellError::new("PING_ARGS", "Kullanım: `ping <host> [adet]`").with_span(call.span)
        })?;
        if host.starts_with('-') {
            return Err(ShellError::new("PING_HOST", "Geçersiz host adı").with_span(call.span));
        }
        let count = call.arg_int(1).unwrap_or(4).clamp(1, 100).to_string();
        let status = ProcessCommand::new("ping")
            .args(["-c", &count, "--", &host])
            .status()
            .map_err(|e| ShellError::new("PING_EXEC", format!("ping çalıştırılamadı: {}", e)).with_span(call.span))?;
        ctx.last_exit_code = status.code().unwrap_or(1);
        Ok(PipelineData::Empty)
    }
}

struct DnsCmd;
impl Command for DnsCmd {
    fn name(&self) -> &str {
        "dns"
    }
    fn description(&self) -> &str {
        "Alan adını IP adreslerine çözümler"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "dns <alan_adı>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let host = call.arg_string(0).ok_or_else(|| {
            ShellError::new("DNS_ARGS", "Kullanım: `dns <alan_adı>`").with_span(call.span)
        })?;
        let addrs = format!("{}:0", host)
            .to_socket_addrs()
            .map_err(|e| ShellError::new("DNS_LOOKUP", format!("DNS çözümlemesi başarısız (`{}`): {}", host, e)).with_span(call.span))?;

        let mut seen = Vec::new();
        for addr in addrs {
            let ip = addr.ip().to_string();
            if !seen.contains(&ip) {
                seen.push(ip);
            }
        }
        let rows: Vec<Value> = seen
            .into_iter()
            .map(|ip| {
                let mut rec = BTreeMap::new();
                rec.insert("host".to_string(), Value::String(host.clone()));
                rec.insert("ip".to_string(), Value::String(ip));
                Value::Record(rec)
            })
            .collect();
        Ok(PipelineData::Value(Value::List(rows)))
    }
}
