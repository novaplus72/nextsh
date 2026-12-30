use nu_ansi_term::Color;
use reedline::{Color as ReedColor, Prompt, PromptEditMode, PromptHistorySearch, PromptHistorySearchStatus};
use shell_config::{PromptConfig, Theme};
use std::borrow::Cow;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Maps theme color names (e.g. `"cyan"`, `"light_blue"`, `"dark_gray"`) to `nu_ansi_term::Color`
/// for syntax highlighting.
pub fn parse_theme_color(name: &str, fallback: Color) -> Color {
    match name.trim().to_ascii_lowercase().as_str() {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "purple" => Color::Purple,
        "cyan" => Color::Cyan,
        "white" => Color::White,
        "dark_gray" | "dark_grey" => Color::DarkGray,
        "light_red" => Color::LightRed,
        "light_green" => Color::LightGreen,
        "light_yellow" => Color::LightYellow,
        "light_blue" => Color::LightBlue,
        "light_magenta" => Color::LightMagenta,
        "light_purple" => Color::LightPurple,
        "light_cyan" => Color::LightCyan,
        "light_gray" | "light_grey" => Color::LightGray,
        _ => fallback,
    }
}

/// Maps theme color names to `reedline::Color` (v0.54+).
pub fn parse_reedline_color(name: &str, fallback: ReedColor) -> ReedColor {
    match name.trim().to_ascii_lowercase().as_str() {
        "black" => ReedColor::Black,
        "red" | "dark_red" => ReedColor::Red,
        "light_red" => ReedColor::LightRed,
        "green" | "dark_green" => ReedColor::Green,
        "light_green" => ReedColor::LightGreen,
        "yellow" | "dark_yellow" => ReedColor::Yellow,
        "light_yellow" => ReedColor::LightYellow,
        "blue" | "dark_blue" => ReedColor::Blue,
        "light_blue" => ReedColor::LightBlue,
        "magenta" | "dark_magenta" | "purple" => ReedColor::Magenta,
        "light_magenta" | "light_purple" => ReedColor::LightMagenta,
        "cyan" | "dark_cyan" => ReedColor::Cyan,
        "light_cyan" => ReedColor::LightCyan,
        "white" => ReedColor::White,
        "dark_gray" | "dark_grey" => ReedColor::DarkGray,
        "light_gray" | "light_grey" | "gray" | "grey" => ReedColor::LightGray,
        _ => fallback,
    }
}

/// Prompt renderer supporting TOML templates, themes, shortened cwd,
/// fast `.git/HEAD` branch detection, exit code indicator, and elapsed duration in RPROMPT.
#[derive(Debug, Clone)]
pub struct NextshPrompt {
    pub last_exit_code: i32,
    pub last_duration_ms: u128,
    config: PromptConfig,
    theme: Theme,
}

impl Default for NextshPrompt {
    fn default() -> Self {
        Self::new()
    }
}

impl NextshPrompt {
    pub fn new() -> Self {
        Self {
            last_exit_code: 0,
            last_duration_ms: 0,
            config: PromptConfig::default(),
            theme: Theme::default(),
        }
    }

    pub fn with_config(config: PromptConfig, theme: Theme) -> Self {
        Self {
            last_exit_code: 0,
            last_duration_ms: 0,
            config,
            theme,
        }
    }

    pub fn update(&mut self, exit_code: i32, duration_ms: u128) {
        self.last_exit_code = exit_code;
        self.last_duration_ms = duration_ms;
    }

    fn formatted_cwd(&self) -> String {
        let Ok(cwd) = env::current_dir() else {
            return "?".to_string();
        };
        if let Some(home) = env::var_os("HOME") {
            let home_path = PathBuf::from(home);
            if let Ok(rel) = cwd.strip_prefix(&home_path) {
                let rel_str = rel.display().to_string();
                return if rel_str.is_empty() {
                    "~".to_string()
                } else {
                    format!("~/{}", rel_str)
                };
            }
        }
        cwd.display().to_string()
    }
}

/// Returns `true` when the working tree has staged or unstaged changes.
pub fn detect_git_dirty(start_dir: &Path) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(start_dir)
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .map(|out| out.status.success() && !out.stdout.is_empty())
        .unwrap_or(false)
}

/// Reads `.git/HEAD` without spawning a subprocess for low-latency prompt rendering.
pub fn detect_git_branch(start_dir: &Path) -> Option<String> {
    let mut dir = Some(start_dir);
    while let Some(current) = dir {
        let head_path = current.join(".git").join("HEAD");
        if head_path.is_file() {
            let content = fs::read_to_string(head_path).ok()?;
            let trimmed = content.trim();
            if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
            return trimmed.get(..7).map(|s| s.to_string());
        }
        dir = current.parent();
    }
    None
}

pub fn format_duration(duration_ms: u128) -> String {
    if duration_ms < 1000 {
        format!("{}ms", duration_ms)
    } else {
        format!("{:.2}s", duration_ms as f64 / 1000.0)
    }
}

impl Prompt for NextshPrompt {
    fn render_prompt_left(&self) -> Cow<'_, str> {
        let cwd = self.formatted_cwd();
        let git = if self.config.show_git_branch {
            env::current_dir()
                .ok()
                .and_then(|d| {
                    let branch = detect_git_branch(&d)?;
                    let dirty = if self.config.show_git_status && detect_git_dirty(&d) {
                        "*"
                    } else {
                        ""
                    };
                    Some(format!(" ({}{})", branch, dirty))
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let rendered = self
            .config
            .left
            .replace("{cwd}", &cwd)
            .replace("{git}", &git);
        Cow::Owned(rendered)
    }

    fn render_prompt_right(&self) -> Cow<'_, str> {
        let duration = if self.config.show_duration && self.last_duration_ms > 0 {
            format_duration(self.last_duration_ms)
        } else {
            String::new()
        };
        let exit_code = if self.config.show_exit_code && self.last_exit_code != 0 {
            format!("x {}", self.last_exit_code)
        } else {
            String::new()
        };
        let rendered = self
            .config
            .right
            .replace("{duration}", &duration)
            .replace("{exit_code}", &exit_code)
            .trim()
            .to_string();
        Cow::Owned(rendered)
    }

    fn render_prompt_indicator(&self, _prompt_mode: PromptEditMode) -> Cow<'_, str> {
        Cow::Owned(self.config.indicator.clone())
    }

    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        Cow::Borrowed(".. ")
    }

    fn render_prompt_history_search_indicator(
        &self,
        history_search: PromptHistorySearch,
    ) -> Cow<'_, str> {
        let prefix = match history_search.status {
            PromptHistorySearchStatus::Passing => "",
            PromptHistorySearchStatus::Failing => "bulunamadı: ",
        };
        Cow::Owned(format!("(geçmiş {})'{}': ", prefix, history_search.term))
    }

    fn get_prompt_color(&self) -> ReedColor {
        parse_reedline_color(&self.theme.prompt_color, ReedColor::Cyan)
    }

    fn get_indicator_color(&self) -> ReedColor {
        if self.last_exit_code == 0 {
            parse_reedline_color(&self.theme.ok_color, ReedColor::Green)
        } else {
            parse_reedline_color(&self.theme.error_color, ReedColor::Red)
        }
    }

    fn get_prompt_right_color(&self) -> ReedColor {
        if self.last_exit_code == 0 {
            parse_reedline_color(&self.theme.rprompt_color, ReedColor::DarkGray)
        } else {
            parse_reedline_color(&self.theme.error_color, ReedColor::Red)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_cleanly() {
        assert_eq!(format_duration(42), "42ms");
        assert_eq!(format_duration(1250), "1.25s");
    }

    #[test]
    fn rprompt_renders_template_fields() {
        let mut p = NextshPrompt::new();
        p.update(0, 18);
        assert_eq!(p.render_prompt_right(), "18ms");
        p.update(127, 350);
        assert_eq!(p.render_prompt_right(), "350ms x 127");
    }

    #[test]
    fn parses_theme_colors() {
        assert_eq!(parse_theme_color("yellow", Color::Cyan), Color::Yellow);
        assert_eq!(parse_theme_color("unknown", Color::Cyan), Color::Cyan);
        assert_eq!(parse_reedline_color("yellow", ReedColor::Cyan), ReedColor::Yellow);
        assert_eq!(parse_reedline_color("dark_gray", ReedColor::Cyan), ReedColor::DarkGray);
    }
}
