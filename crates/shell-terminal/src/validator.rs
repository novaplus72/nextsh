use reedline::{ValidationResult, Validator};

/// Multi-line input validator for unclosed quotes, braces, or trailing backslash.
pub struct NextshValidator;

impl NextshValidator {
    pub fn needs_continuation(src: &str) -> bool {
        let trimmed_end = src.trim_end_matches(['\r', '\n']);
        if trimmed_end.ends_with('\\') {
            return true;
        }

        let mut in_single = false;
        let mut in_double = false;
        let mut escape = false;
        let mut brace_depth: i32 = 0;

        for ch in src.chars() {
            if escape {
                escape = false;
                continue;
            }
            if in_double && ch == '\\' {
                escape = true;
                continue;
            }
            if ch == '\'' && !in_double {
                in_single = !in_single;
                continue;
            }
            if ch == '"' && !in_single {
                in_double = !in_double;
                continue;
            }
            if !in_single && !in_double {
                match ch {
                    '{' => brace_depth += 1,
                    '}' => brace_depth -= 1,
                    _ => {}
                }
            }
        }

        in_single || in_double || brace_depth > 0
    }
}

impl Validator for NextshValidator {
    fn validate(&self, line: &str) -> ValidationResult {
        if Self::needs_continuation(line) {
            ValidationResult::Incomplete
        } else {
            ValidationResult::Complete
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_incomplete_blocks_and_quotes() {
        assert!(NextshValidator::needs_continuation("if $x > 1 {"));
        assert!(NextshValidator::needs_continuation("echo \"merhaba"));
        assert!(NextshValidator::needs_continuation("ls \\"));
        assert!(!NextshValidator::needs_continuation("if $x > 1 { echo ok }"));
        assert!(!NextshValidator::needs_continuation("echo \"merhaba\""));
    }
}
