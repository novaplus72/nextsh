use serde::{Deserialize, Serialize};
use shell_core::ExecutionContext;
use shell_pipeline::ShellError;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellConfig {
    pub profile: String,
    pub theme: String,
    pub prompt: PromptConfig,
    pub aliases: BTreeMap<String, String>,
    pub keybindings: BTreeMap<String, String>,
    pub completions: BTreeMap<String, Vec<String>>,
    pub plugins: BTreeMap<String, toml::Value>,
    pub startup_script: Option<String>,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            profile: "default".to_string(),
            theme: "default".to_string(),
            prompt: PromptConfig::default(),
            aliases: BTreeMap::new(),
            keybindings: BTreeMap::new(),
            completions: BTreeMap::new(),
            plugins: BTreeMap::new(),
            startup_script: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptConfig {
    pub left: String,
    pub right: String,
    pub indicator: String,
    pub show_git_branch: bool,
    pub show_git_status: bool,
    pub show_duration: bool,
    pub show_exit_code: bool,
}

impl Default for PromptConfig {
    fn default() -> Self {
        Self {
            left: "{cwd}{git}".to_string(),
            right: "{duration} {exit_code}".to_string(),
            indicator: " > ".to_string(),
            show_git_branch: true,
            show_git_status: false,
            show_duration: true,
            show_exit_code: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub prompt_color: String,
    pub rprompt_color: String,
    pub ok_color: String,
    pub error_color: String,
    pub builtin_color: String,
    pub keyword_color: String,
    pub string_color: String,
    pub variable_color: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "default".to_string(),
            prompt_color: "cyan".to_string(),
            rprompt_color: "dark_gray".to_string(),
            ok_color: "green".to_string(),
            error_color: "red".to_string(),
            builtin_color: "cyan".to_string(),
            keyword_color: "magenta".to_string(),
            string_color: "yellow".to_string(),
            variable_color: "light_blue".to_string(),
        }
    }
}

impl Theme {
    pub fn builtin(name: &str) -> Self {
        match name {
            "ocean" => Self {
                name: "ocean".to_string(),
                prompt_color: "light_blue".to_string(),
                rprompt_color: "cyan".to_string(),
                ok_color: "light_cyan".to_string(),
                error_color: "light_red".to_string(),
                builtin_color: "light_blue".to_string(),
                keyword_color: "blue".to_string(),
                string_color: "light_green".to_string(),
                variable_color: "cyan".to_string(),
            },
            "solar" => Self {
                name: "solar".to_string(),
                prompt_color: "yellow".to_string(),
                rprompt_color: "dark_gray".to_string(),
                ok_color: "green".to_string(),
                error_color: "red".to_string(),
                builtin_color: "light_yellow".to_string(),
                keyword_color: "light_red".to_string(),
                string_color: "green".to_string(),
                variable_color: "cyan".to_string(),
            },
            "high_contrast" => Self {
                name: "high_contrast".to_string(),
                prompt_color: "white".to_string(),
                rprompt_color: "light_gray".to_string(),
                ok_color: "light_green".to_string(),
                error_color: "light_red".to_string(),
                builtin_color: "light_cyan".to_string(),
                keyword_color: "light_yellow".to_string(),
                string_color: "light_green".to_string(),
                variable_color: "light_magenta".to_string(),
            },
            "light" => Self {
                name: "light".to_string(),
                prompt_color: "blue".to_string(),
                rprompt_color: "dark_gray".to_string(),
                ok_color: "green".to_string(),
                error_color: "red".to_string(),
                builtin_color: "blue".to_string(),
                keyword_color: "magenta".to_string(),
                string_color: "green".to_string(),
                variable_color: "cyan".to_string(),
            },
            _ => Self::default(),
        }
    }

    pub fn load(name: &str) -> Self {
        if let Some(dir) = config_dir() {
            let custom_path = dir.join("themes").join(format!("{}.toml", name));
            if let Ok(content) = fs::read_to_string(custom_path) {
                if let Ok(theme) = toml::from_str::<Theme>(&content) {
                    return theme;
                }
            }
        }
        Self::builtin(name)
    }
}

/// Resolves `~/.config/nextsh` (or `$XDG_CONFIG_HOME/nextsh`).
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("nextsh"))
}

pub fn load_config() -> ShellConfig {
    let Some(dir) = config_dir() else {
        return ShellConfig::default();
    };
    let path = dir.join("config.toml");
    load_config_from(&path).unwrap_or_default()
}

pub fn load_config_from(path: &Path) -> Result<ShellConfig, ShellError> {
    const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
    let meta = fs::metadata(path)
        .map_err(|e| ShellError::new("CONFIG_READ", format!("Yapılandırma denetlenemedi: {}", e)))?;
    if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES {
        return Err(ShellError::new("CONFIG_TOO_LARGE", "Yapılandırma dosyası 1 MiB sınırını aşıyor"));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| ShellError::new("CONFIG_READ", format!("Yapılandırma okunamadı: {}", e)))?;
    toml::from_str(&raw)
        .map_err(|e| ShellError::new("CONFIG_PARSE", format!("config.toml ayrıştırılamadı: {}", e)))
}

/// Applies configured aliases and runs the startup script (if present).
pub fn apply_config(ctx: &mut ExecutionContext, cfg: &ShellConfig) -> Result<(), ShellError> {
    for (name, target) in &cfg.aliases {
        let parts: Vec<String> = target.split_whitespace().map(String::from).collect();
        if !parts.is_empty() {
            ctx.set_alias(name.clone(), parts);
        }
    }

    let script_path = cfg
        .startup_script
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| config_dir().map(|d| d.join("init.nsh")));

    if let Some(path) = script_path {
        if path.is_file() {
            let content = fs::read_to_string(&path)
                .map_err(|e| ShellError::new("INIT_READ", format!("Başlangıç betiği okunamadı: {}", e)))?;
            let _ = shell_core::execute(ctx, &content)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toml_config_with_aliases_and_completions() {
        let raw = r#"
theme = "ocean"
profile = "dev"

[aliases]
ll = "ls -la"

[completions]
deploy = ["staging", "prod"]
"#;
        let cfg: ShellConfig = toml::from_str(raw).unwrap();
        assert_eq!(cfg.theme, "ocean");
        assert_eq!(cfg.profile, "dev");
        assert_eq!(cfg.aliases.get("ll").map(String::as_str), Some("ls -la"));
        assert_eq!(cfg.completions.get("deploy").map(Vec::len), Some(2));
    }

    #[test]
    fn loads_builtin_theme() {
        let t = Theme::builtin("solar");
        assert_eq!(t.name, "solar");
        assert_eq!(t.prompt_color, "yellow");
        let hc = Theme::builtin("high_contrast");
        assert_eq!(hc.name, "high_contrast");
        assert_eq!(hc.prompt_color, "white");
        let light = Theme::builtin("light");
        assert_eq!(light.name, "light");
    }
}
