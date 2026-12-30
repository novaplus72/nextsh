use serde::{Deserialize, Serialize};
use shell_core::{Command, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PluginKind {
    /// Out-of-process native Rust plugin communicating via JSON over stdio (ABI-safe).
    NativeIpc,
    /// Sandboxed WebAssembly plugin (Wasmtime/WASI host boundary).
    Wasm,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginPermissions {
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub network: bool,
    pub env: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    pub description: String,
    pub kind: PluginKind,
    pub entrypoint: String,
    #[serde(default)]
    pub permissions: PluginPermissions,
}

impl PluginManifest {
    pub fn load(path: &Path) -> Result<Self, ShellError> {
        const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
        let meta = fs::metadata(path)
            .map_err(|e| ShellError::new("PLUGIN_MANIFEST_READ", format!("Manifest denetlenemedi: {}", e)))?;
        if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
            return Err(ShellError::new("PLUGIN_MANIFEST_TOO_LARGE", "Eklenti manifesti 1 MiB sınırını aşıyor"));
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| ShellError::new("PLUGIN_MANIFEST_READ", format!("Eklenti manifesti okunamadı: {}", e)))?;
        let manifest: Self = toml::from_str(&raw)
            .map_err(|e| ShellError::new("PLUGIN_MANIFEST_PARSE", format!("Manifest ayrıştırılamadı: {}", e)))?;
        validate_manifest(&manifest)?;
        Ok(manifest)
    }
}

/// Validates plugin name and entrypoint to prevent path traversal and command shadowing.
pub fn validate_manifest(manifest: &PluginManifest) -> Result<(), ShellError> {
    let name = manifest.name.trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ShellError::new(
            "PLUGIN_INVALID_NAME",
            format!("Geçersiz eklenti adı: `{}` (yalnızca harf, rakam, `-` ve `_`)", manifest.name),
        ));
    }

    let entry_path = Path::new(&manifest.entrypoint);
    if manifest.entrypoint.trim().is_empty()
        || entry_path.is_absolute()
        || manifest.entrypoint.starts_with('/')
        || manifest.entrypoint.starts_with('\\')
    {
        return Err(ShellError::new(
            "PLUGIN_INVALID_ENTRY",
            "Eklenti `entrypoint` göreli bir dosya yolu olmalıdır",
        ));
    }
    for comp in entry_path.components() {
        if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
            return Err(ShellError::new(
                "PLUGIN_PATH_TRAVERSAL",
                format!("Güvensiz eklenti yolu reddedildi: `{}`", manifest.entrypoint),
            ));
        }
    }
    Ok(())
}

/// Resolves `entrypoint` strictly inside `plugin_dir` using canonical path checks.
fn resolve_safe_entrypoint(plugin_dir: &Path, entrypoint: &str) -> Result<PathBuf, ShellError> {
    let dir_canon = fs::canonicalize(plugin_dir)
        .map_err(|e| ShellError::new("PLUGIN_DIR", format!("Eklenti dizini çözümlenemedi: {}", e)))?;
    let exe_canon = fs::canonicalize(plugin_dir.join(entrypoint))
        .map_err(|e| ShellError::new("PLUGIN_ENTRY", format!("Eklenti dosyası çözümlenemedi: {}", e)))?;
    if !exe_canon.starts_with(&dir_canon) || !exe_canon.is_file() {
        return Err(ShellError::new(
            "PLUGIN_PATH_TRAVERSAL",
            "Eklenti yürütülebilir dosyası eklenti dizininin dışına çıkamaz",
        ));
    }
    Ok(exe_canon)
}

/// Safe out-of-process native Rust plugin wrapper communicating over JSON stdio.
pub struct IpcPluginCommand {
    manifest: PluginManifest,
    executable: PathBuf,
}

impl IpcPluginCommand {
    pub fn new(manifest: PluginManifest, executable: PathBuf) -> Self {
        Self { manifest, executable }
    }
}

impl Command for IpcPluginCommand {
    fn name(&self) -> &str {
        &self.manifest.name
    }
    fn description(&self) -> &str {
        &self.manifest.description
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: format!("{} [argümanlar...]", self.manifest.name),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let payload = serde_json::json!({
            "command": call.name,
            "args": call.args.iter().map(Value::to_plain_string).collect::<Vec<_>>(),
            "input": input.into_value().to_plain_string(),
        });

        const MAX_PLUGIN_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;
        const PLUGIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

        let mut cmd = ProcessCommand::new(&self.executable);
        cmd.env_clear();
        for key in ["PATH", "HOME", "USERPROFILE", "LANG", "LC_ALL", "TMPDIR", "TERM"] {
            if let Ok(val) = std::env::var(key) {
                cmd.env(key, val);
            }
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| ShellError::new("PLUGIN_SPAWN", format!("Eklenti başlatılamadı `{}`: {}", self.manifest.name, e)))?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload.to_string().as_bytes());
        }

        let start = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if start.elapsed() > PLUGIN_TIMEOUT {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(ShellError::new(
                            "PLUGIN_TIMEOUT",
                            format!("Eklenti `{}` zaman aşımına uğradı (15 sn)", self.manifest.name),
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => {
                    return Err(ShellError::new("PLUGIN_WAIT", format!("Eklenti hatası `{}`: {}", self.manifest.name, e)));
                }
            }
        };

        let mut buf = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            use std::io::Read;
            stdout
                .take(MAX_PLUGIN_OUTPUT_BYTES)
                .read_to_end(&mut buf)
                .map_err(|e| ShellError::new("PLUGIN_READ", format!("Eklenti çıktısı okunamadı: {}", e)))?;
        }

        if !status.success() {
            return Err(ShellError::new(
                "PLUGIN_EXIT",
                format!("Eklenti `{}` hata koduyla sonlandı: {}", self.manifest.name, status.code().unwrap_or(1)),
            ));
        }

        let text = String::from_utf8_lossy(&buf).trim_end().to_string();
        Ok(PipelineData::Value(Value::String(text)))
    }
}

/// Discovers and registers plugins from `~/.local/share/nextsh/plugins/<name>/manifest.toml`.
pub fn load_plugins_from_dir(ctx: &mut ExecutionContext, dir: &Path) -> Vec<PluginManifest> {
    let mut loaded = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return loaded;
    };
    for entry in entries.flatten() {
        let plugin_dir = entry.path();
        let manifest_path = plugin_dir.join("manifest.toml");
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(manifest) = PluginManifest::load(&manifest_path) else {
            continue;
        };
        // Never allow a third-party plugin to shadow an existing built-in command.
        if ctx.commands.contains_key(&manifest.name) {
            eprintln!("Güvenlik uyarısı: `{}` eklentisi mevcut yerleşik komutu gölgeleyemez.", manifest.name);
            continue;
        }
        if manifest.kind == PluginKind::NativeIpc {
            if let Ok(exe) = resolve_safe_entrypoint(&plugin_dir, &manifest.entrypoint) {
                ctx.register_command(Arc::new(IpcPluginCommand::new(manifest.clone(), exe)));
                loaded.push(manifest);
            }
        } else {
            loaded.push(manifest);
        }
    }
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_and_absolute_entrypoints() {
        let bad_rel = PluginManifest {
            name: "evil".to_string(),
            version: "0.1.0".to_string(),
            description: "x".to_string(),
            kind: PluginKind::NativeIpc,
            entrypoint: "../../bin/sh".to_string(),
            permissions: PluginPermissions::default(),
        };
        assert_eq!(validate_manifest(&bad_rel).unwrap_err().code, "PLUGIN_PATH_TRAVERSAL");

        let bad_abs = PluginManifest {
            entrypoint: "/bin/sh".to_string(),
            ..bad_rel
        };
        assert_eq!(validate_manifest(&bad_abs).unwrap_err().code, "PLUGIN_INVALID_ENTRY");
    }

    #[test]
    fn parses_valid_plugin_manifest() {
        let raw = r#"
name = "hello-plugin"
version = "0.1.0"
description = "Örnek eklenti"
kind = "wasm"
entrypoint = "plugin.wasm"

[permissions]
fs_read = ["/tmp"]
network = false
env = false
"#;
        let m: PluginManifest = toml::from_str(raw).unwrap();
        assert!(validate_manifest(&m).is_ok());
        assert_eq!(m.name, "hello-plugin");
    }
}
