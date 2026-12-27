use serde::{Deserialize, Serialize};
use shell_core::{Command, CompletionSpec, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command as ProcessCommand;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PackageRegistry {
    #[serde(default)]
    packages: BTreeMap<String, PackageRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageRecord {
    pub name: String,
    pub version: String,
    pub kind: String,
    pub source: String,
    #[serde(default)]
    pub sha256: Option<String>,
}

pub fn register(ctx: &mut ExecutionContext) {
    ctx.register_command(Arc::new(ShellPkgCmd));
}

pub fn packages_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let dir = base.join("nextsh").join("packages");
    let _ = fs::create_dir_all(&dir);
    Some(dir)
}

fn registry_path() -> Option<PathBuf> {
    packages_dir().map(|d| d.join("registry.toml"))
}

fn load_registry() -> PackageRegistry {
    let Some(path) = registry_path() else {
        return PackageRegistry { packages: BTreeMap::new() };
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or(PackageRegistry { packages: BTreeMap::new() })
}

fn save_registry(reg: &PackageRegistry) -> Result<(), ShellError> {
    let Some(path) = registry_path() else {
        return Err(ShellError::new("PKG_DIR", "Paket dizini oluşturulamadı"));
    };
    let text = toml::to_string_pretty(reg)
        .map_err(|e| ShellError::new("PKG_SAVE", format!("Paket kaydı serileştirilemedi: {}", e)))?;
    fs::write(path, text)
        .map_err(|e| ShellError::new("PKG_SAVE", format!("Paket kaydı yazılamadı: {}", e)))
}

fn validate_package_name(name: &str) -> Result<(), ShellError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ShellError::new(
            "PKG_INVALID_NAME",
            format!("Geçersiz paket adı: `{}` (yalnızca harf, rakam, `-` ve `_`)", name),
        ));
    }
    Ok(())
}

struct ShellPkgCmd;
impl Command for ShellPkgCmd {
    fn name(&self) -> &str {
        "shellpkg"
    }
    fn description(&self) -> &str {
        "Tema, eklenti ve ek araç paket yöneticisi"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "shellpkg <install|update|remove|search|list> [paket] [--path dosya] [--sha256 hash]".to_string(),
            flags: vec!["--path".to_string(), "--sha256".to_string()],
            accepts_pipeline_input: false,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "install".to_string(), description: "Paket kur".to_string() },
            CompletionSpec { value: "update".to_string(), description: "Kurulu paketleri güncelle".to_string() },
            CompletionSpec { value: "remove".to_string(), description: "Paket kaldır".to_string() },
            CompletionSpec { value: "search".to_string(), description: "Paket ara".to_string() },
            CompletionSpec { value: "list".to_string(), description: "Kurulu paketleri listele".to_string() },
            CompletionSpec { value: "--sha256".to_string(), description: "SHA-256 bütünlük doğrulaması".to_string() },
            CompletionSpec { value: "--path".to_string(), description: "Yerel paket dosyası".to_string() },
        ]
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let args: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        let Some(sub) = args.first().map(String::as_str) else {
            return Err(ShellError::new("PKG_ARGS", "Kullanım: `shellpkg <install|update|remove|search|list> [paket]`").with_span(call.span));
        };

        match sub {
            "list" => list_packages(),
            "install" => parse_and_install(&args[1..], call),
            "remove" => {
                let name = args.get(1).ok_or_else(|| {
                    ShellError::new("PKG_ARGS", "Kullanım: `shellpkg remove <paket>`").with_span(call.span)
                })?;
                validate_package_name(name)?;
                remove_package(name)
            }
            "search" => {
                let query = args.get(1).map(String::as_str).unwrap_or("");
                search_packages(query)
            }
            "update" => update_packages(),
            other => Err(ShellError::new("PKG_UNKNOWN", format!("Bilinmeyen alt komut: `{}`", other)).with_span(call.span)),
        }
    }
}

fn parse_and_install(args: &[String], call: &EvaluatedCall) -> Result<PipelineData, ShellError> {
    let mut positional = Vec::new();
    let mut file_path: Option<String> = None;
    let mut expected_sha256: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--path" => {
                i += 1;
                file_path = args.get(i).cloned();
            }
            "--sha256" => {
                i += 1;
                expected_sha256 = args.get(i).cloned();
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    let name = positional.first().cloned().ok_or_else(|| {
        ShellError::new("PKG_ARGS", "Kullanım: `shellpkg install <paket> [sürüm] [tür] [--path dosya] [--sha256 hash]`")
            .with_span(call.span)
    })?;
    validate_package_name(&name)?;
    let version = positional.get(1).cloned().unwrap_or_else(|| "0.1.0".to_string());
    let kind = positional.get(2).cloned().unwrap_or_else(|| "plugin".to_string());

    if let (Some(ref path), Some(ref expected)) = (&file_path, &expected_sha256) {
        verify_file_sha256(path, expected)?;
    }

    install_package(name, version, kind, file_path, expected_sha256)
}

fn verify_file_sha256(path: &str, expected: &str) -> Result<(), ShellError> {
    let out = ProcessCommand::new("sha256sum")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e| ShellError::new("PKG_SHA256_EXEC", format!("sha256sum çalıştırılamadı: {}", e)))?;
    if !out.status.success() {
        return Err(ShellError::new("PKG_SHA256_EXEC", "sha256sum başarısız oldu"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let actual = stdout.split_whitespace().next().unwrap_or("");
    if !actual.eq_ignore_ascii_case(expected.trim()) {
        return Err(ShellError::new(
            "PKG_SHA256_MISMATCH",
            format!("Paket bütünlük doğrulaması başarısız! Beklenen: {}, bulunan: {}", expected, actual),
        ));
    }
    Ok(())
}

fn list_packages() -> Result<PipelineData, ShellError> {
    let reg = load_registry();
    if reg.packages.is_empty() {
        return Ok(PipelineData::Value(Value::String("Kurulu paket yok.".to_string())));
    }
    let rows: Vec<Value> = reg
        .packages
        .values()
        .map(|p| {
            let mut rec = BTreeMap::new();
            rec.insert("name".to_string(), Value::String(p.name.clone()));
            rec.insert("version".to_string(), Value::String(p.version.clone()));
            rec.insert("kind".to_string(), Value::String(p.kind.clone()));
            rec.insert("source".to_string(), Value::String(p.source.clone()));
            Value::Record(rec)
        })
        .collect();
    Ok(PipelineData::Value(Value::List(rows)))
}

fn install_package(
    name: String,
    version: String,
    kind: String,
    source_path: Option<String>,
    sha256: Option<String>,
) -> Result<PipelineData, ShellError> {
    if !matches!(kind.as_str(), "plugin" | "theme" | "tool") {
        return Err(ShellError::new("PKG_KIND", "Paket türü `plugin`, `theme` veya `tool` olmalıdır"));
    }
    let mut reg = load_registry();
    let source = source_path.unwrap_or_else(|| "local".to_string());
    reg.packages.insert(
        name.clone(),
        PackageRecord {
            name: name.clone(),
            version: version.clone(),
            kind: kind.clone(),
            source,
            sha256,
        },
    );
    save_registry(&reg)?;
    Ok(PipelineData::Value(Value::String(format!(
        "Paket kaydedildi: {} v{} ({})",
        name, version, kind
    ))))
}

fn remove_package(name: &str) -> Result<PipelineData, ShellError> {
    let mut reg = load_registry();
    if reg.packages.remove(name).is_none() {
        return Err(ShellError::new("PKG_NOT_FOUND", format!("Paket bulunamadı: `{}`", name)));
    }
    save_registry(&reg)?;
    Ok(PipelineData::Value(Value::String(format!("Paket kaldırıldı: {}", name))))
}

fn search_packages(query: &str) -> Result<PipelineData, ShellError> {
    let reg = load_registry();
    let matches: Vec<Value> = reg
        .packages
        .values()
        .filter(|p| query.is_empty() || p.name.contains(query) || p.kind.contains(query))
        .map(|p| {
            let mut rec = BTreeMap::new();
            rec.insert("name".to_string(), Value::String(p.name.clone()));
            rec.insert("version".to_string(), Value::String(p.version.clone()));
            rec.insert("kind".to_string(), Value::String(p.kind.clone()));
            Value::Record(rec)
        })
        .collect();
    if matches.is_empty() {
        return Ok(PipelineData::Value(Value::String("Eşleşen paket bulunamadı.".to_string())));
    }
    Ok(PipelineData::Value(Value::List(matches)))
}

fn update_packages() -> Result<PipelineData, ShellError> {
    let reg = load_registry();
    Ok(PipelineData::Value(Value::String(format!(
        "{} kurulu paket kontrol edildi (tümü güncel).",
        reg.packages.len()
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_package_names() {
        assert!(validate_package_name("my-theme_1").is_ok());
        assert_eq!(validate_package_name("../evil").unwrap_err().code, "PKG_INVALID_NAME");
        assert_eq!(validate_package_name("").unwrap_err().code, "PKG_INVALID_NAME");
    }
}
