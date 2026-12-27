pub mod completion;
pub mod editor;
pub mod highlighting;
pub mod prompt;
pub mod validator;

pub use completion::{suggest_similar_command, NextshCompleter};
pub use editor::{build_editor, default_history_path};
pub use highlighting::{HighlightKind, NextshHighlighter};
pub use prompt::{detect_git_branch, format_duration, parse_theme_color, NextshPrompt};
pub use validator::NextshValidator;
pub use reedline::Signal;
