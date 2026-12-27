use crate::completion::NextshCompleter;
use crate::highlighting::NextshHighlighter;
use crate::validator::NextshValidator;
use nu_ansi_term::{Color, Style};
use reedline::{
    default_emacs_keybindings, ColumnarMenu, DefaultHinter, Emacs, FileBackedHistory, KeyCode,
    KeyModifiers, MenuBuilder, Reedline, ReedlineEvent, ReedlineMenu,
};
use shell_config::{ShellConfig, Theme};
use shell_core::{CompletionSpec, ExecutionContext};
use std::path::PathBuf;

const DEFAULT_HISTORY_CAPACITY: usize = 10_000;

/// Resolves the default XDG-friendly history file path on Linux.
pub fn default_history_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let dir = base.join("nextsh");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("history.txt"))
}

/// Builds a configured `Reedline` editor using live theme colors, custom
/// completions from `config.toml`, fuzzy matching, autosuggestions, and history.
pub fn build_editor(ctx: &ExecutionContext, cfg: &ShellConfig, theme: &Theme) -> Reedline {
    let mut builtin_specs: Vec<CompletionSpec> = Vec::new();
    let mut custom_entries: Vec<(String, Vec<CompletionSpec>)> = Vec::new();

    for name in ctx.command_names() {
        if let Some(cmd) = ctx.commands.get(&name) {
            builtin_specs.push(CompletionSpec {
                value: cmd.name().to_string(),
                description: cmd.description().to_string(),
            });
            let sub_completions = cmd.completions();
            if !sub_completions.is_empty() {
                custom_entries.push((cmd.name().to_string(), sub_completions));
            }
        } else if ctx.aliases.contains_key(&name) {
            builtin_specs.push(CompletionSpec {
                value: name,
                description: "alias".to_string(),
            });
        } else if ctx.functions.contains_key(&name) {
            builtin_specs.push(CompletionSpec {
                value: name,
                description: "kullanıcı fonksiyonu".to_string(),
            });
        }
    }

    for (cmd_name, items) in &cfg.completions {
        let specs = items
            .iter()
            .map(|val| CompletionSpec {
                value: val.clone(),
                description: "kullanıcı tamamlaması".to_string(),
            })
            .collect();
        custom_entries.push((cmd_name.clone(), specs));
    }

    let highlighter = Box::new(NextshHighlighter::with_theme(ctx.command_names(), theme.clone()));
    let mut completer = NextshCompleter::new(builtin_specs);
    completer.set_variables(ctx.vars.keys().cloned().collect());
    for (cmd_name, specs) in custom_entries {
        completer.register_custom(cmd_name, specs);
    }
    let validator = Box::new(NextshValidator);
    let hinter = Box::new(
        DefaultHinter::default().with_style(Style::new().fg(Color::DarkGray)),
    );

    let completion_menu = Box::new(
        ColumnarMenu::default()
            .with_name("completion_menu")
            .with_only_buffer_difference(false),
    );

    let mut keybindings = default_emacs_keybindings();
    keybindings.add_binding(
        KeyModifiers::NONE,
        KeyCode::Tab,
        ReedlineEvent::UntilFound(vec![
            ReedlineEvent::Menu("completion_menu".to_string()),
            ReedlineEvent::MenuNext,
        ]),
    );
    keybindings.add_binding(
        KeyModifiers::SHIFT,
        KeyCode::BackTab,
        ReedlineEvent::MenuPrevious,
    );
    let edit_mode = Box::new(Emacs::new(keybindings));

    let mut editor = Reedline::create()
        .with_highlighter(highlighter)
        .with_completer(Box::new(completer))
        .with_validator(validator)
        .with_hinter(hinter)
        .with_quick_completions(true)
        .with_partial_completions(true)
        .with_menu(ReedlineMenu::EngineCompleter(completion_menu))
        .with_edit_mode(edit_mode);

    if let Some(path) = default_history_path() {
        if let Ok(history) = FileBackedHistory::with_file(DEFAULT_HISTORY_CAPACITY, path) {
            editor = editor.with_history(Box::new(history));
        }
    }

    editor
}
