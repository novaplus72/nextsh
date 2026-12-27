use shell_core::{Command, CompletionSpec, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command as ProcessCommand;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn register(ctx: &mut ExecutionContext) {
    ctx.register_command(Arc::new(WgetCmd));
}

struct WgetCmd;
impl Command for WgetCmd {
    fn name(&self) -> &str {
        "wget"
    }
    fn description(&self) -> &str {
        "HTTP/HTTPS dosya indirici (devam ettirme, yeniden deneme, çoklu URL, SHA-256 kontrolü ve geçmiş)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "wget [-O dosya] [--continue] [--retries N] [--sha256 HASH] <url...>".to_string(),
            flags: vec!["-O".to_string(), "--continue".to_string(), "--retries".to_string(), "--sha256".to_string(), "--history".to_string()],
            accepts_pipeline_input: false,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "-O".to_string(), description: "Çıktı dosya yolu".to_string() },
            CompletionSpec { value: "--continue".to_string(), description: "Kaldığı yerden devam et".to_string() },
            CompletionSpec { value: "--retries".to_string(), description: "Hata durumunda tekrar sayısı".to_string() },
            CompletionSpec { value: "--sha256".to_string(), description: "SHA-256 bütünlük doğrulaması".to_string() },
            CompletionSpec { value: "--history".to_string(), description: "İndirme geçmişini göster".to_string() },
        ]
    }
    fn run(&self, ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let args: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        if args.is_empty() {
            return Err(ShellError::new("WGET_ARGS", "Kullanım: `wget [seçenekler] <url...>`").with_span(call.span));
        }
        if args.iter().any(|a| a == "--history") {
            return show_history();
        }

        let mut output_path: Option<String> = None;
        let mut resume = false;
        let mut retries: usize = 3;
        let mut expected_sha256: Option<String> = None;
        let mut urls: Vec<String> = Vec::new();

        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "-O" | "--output" => {
                    i += 1;
                    output_path = args.get(i).cloned();
                }
                "-c" | "--continue" => resume = true,
                "--retries" => {
                    i += 1;
                    retries = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(3).min(20);
                }
                "--sha256" => {
                    i += 1;
                    expected_sha256 = args.get(i).cloned();
                }
                other if other.starts_with("http://") || other.starts_with("https://") => {
                    urls.push(other.to_string());
                }
                other => {
                    return Err(ShellError::new("WGET_ARG", format!("Bilinmeyen argüman veya geçersiz URL: `{}`", other)).with_span(call.span));
                }
            }
            i += 1;
        }

        if urls.is_empty() {
            return Err(ShellError::new("WGET_NO_URL", "En az bir HTTP/HTTPS URL belirtin").with_span(call.span));
        }

        for url in &urls {
            let target = if urls.len() == 1 {
                output_path.clone().unwrap_or_else(|| sanitize_filename(&filename_from_url(url)))
            } else {
                sanitize_filename(&filename_from_url(url))
            };

            download_with_retry(url, &target, resume, retries, call)?;

            if let Some(ref expected) = expected_sha256 {
                verify_sha256(&target, expected, call)?;
            }

            append_history(url, &target);
        }

        ctx.last_exit_code = 0;
        Ok(PipelineData::Empty)
    }
}

fn filename_from_url(url: &str) -> String {
    let trimmed = url.split(['?', '#']).next().unwrap_or(url);
    trimmed
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("index.html")
        .to_string()
}

/// Prevents path traversal, control characters, and option-injection names derived from URLs.
pub fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "download.bin".to_string();
    }
    if cleaned.starts_with('-') {
        format!("_{}", cleaned)
    } else {
        cleaned
    }
}

fn download_with_retry(
    url: &str,
    output: &str,
    resume: bool,
    retries: usize,
    call: &EvaluatedCall,
) -> Result<(), ShellError> {
    let mut last_err = String::new();
    for attempt in 1..=retries.max(1) {
        let mut cmd = ProcessCommand::new("curl");
        cmd.arg("-f")
            .arg("-L")
            .arg("--proto")
            .arg("=http,https")
            .arg("--progress-bar")
            .arg("-o")
            .arg(output);
        if resume {
            cmd.arg("-C").arg("-");
        }
        // `--` guarantees URL is never parsed as a curl option.
        cmd.arg("--").arg(url);

        match cmd.status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last_err = format!("çıkış kodu {}", status.code().unwrap_or(-1)),
            Err(e) => {
                return Err(ShellError::new(
                    "WGET_BACKEND",
                    format!("İndirme aracı (`curl`) çalıştırılamadı: {}", e),
                )
                .with_span(call.span));
            }
        }

        if attempt < retries {
            eprintln!("İndirme başarısız (deneme {}/{}): {} — yeniden deneniyor...", attempt, retries, last_err);
        }
    }

    Err(ShellError::new(
        "WGET_FAILED",
        format!("`{}` indirilemedi ({} deneme): {}", url, retries, last_err),
    )
    .with_span(call.span))
}

fn verify_sha256(path: &str, expected: &str, call: &EvaluatedCall) -> Result<(), ShellError> {
    let out = ProcessCommand::new("sha256sum")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e| ShellError::new("SHA256_EXEC", format!("sha256sum çalıştırılamadı: {}", e)).with_span(call.span))?;
    if !out.status.success() {
        return Err(ShellError::new("SHA256_EXEC", "sha256sum başarısız oldu").with_span(call.span));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let actual = stdout.split_whitespace().next().unwrap_or("");
    if !actual.eq_ignore_ascii_case(expected.trim()) {
        return Err(ShellError::new(
            "SHA256_MISMATCH",
            format!("Bütünlük doğrulaması başarısız! Beklenen: {}, bulunan: {}", expected, actual),
        )
        .with_span(call.span));
    }
    Ok(())
}

fn history_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let dir = base.join("nextsh");
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("downloads.log"))
}

fn append_history(url: &str, path: &str) {
    let Some(file_path) = history_file() else {
        return;
    };
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file_path) {
        let _ = writeln!(f, "{}\t{}\t{}", ts, path, url);
    }
}

fn show_history() -> Result<PipelineData, ShellError> {
    let Some(file_path) = history_file() else {
        return Ok(PipelineData::Value(Value::String("İndirme geçmişi yok.".to_string())));
    };
    let content = fs::read_to_string(file_path).unwrap_or_default();
    if content.trim().is_empty() {
        return Ok(PipelineData::Value(Value::String("İndirme geçmişi boş.".to_string())));
    }
    Ok(PipelineData::Value(Value::String(content.trim_end().to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_url_filenames() {
        assert_eq!(sanitize_filename(".."), "download.bin");
        assert_eq!(sanitize_filename("-o"), "_-o");
        assert_eq!(sanitize_filename("a/b\\c.tar.gz"), "abc.tar.gz");
    }
}
