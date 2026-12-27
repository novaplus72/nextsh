use crate::builtins::register_default_builtins;
use crate::command::Command;
use shell_lang::ast::Program;
use shell_pipeline::{ShellError, Span, Value};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Variable {
    pub value: Value,
    pub mutable: bool,
}

pub struct BackgroundJob {
    pub id: usize,
    pub command: String,
    pub child: std::process::Child,
}

#[derive(Debug, Clone)]
pub struct UserFunction {
    pub params: Vec<String>,
    pub body: Program,
}

/// Runtime state of a shell session.
pub struct ExecutionContext {
    pub vars: HashMap<String, Variable>,
    pub aliases: HashMap<String, Vec<String>>,
    pub functions: HashMap<String, UserFunction>,
    pub commands: HashMap<String, Arc<dyn Command>>,
    pub last_exit_code: i32,
    pub should_exit: bool,
    pub capture_external_stdout: bool,
    pub call_depth: usize,
    pub jobs: Vec<BackgroundJob>,
    pub next_job_id: usize,
}

impl Default for ExecutionContext {
    fn default() -> Self {
        Self::new()
    }
}

impl ExecutionContext {
    pub fn new() -> Self {
        let mut ctx = Self {
            vars: HashMap::new(),
            aliases: HashMap::new(),
            functions: HashMap::new(),
            commands: HashMap::new(),
            last_exit_code: 0,
            should_exit: false,
            capture_external_stdout: false,
            call_depth: 0,
            jobs: Vec::new(),
            next_job_id: 1,
        };
        register_default_builtins(&mut ctx);
        ctx
    }

    pub fn register_command(&mut self, cmd: Arc<dyn Command>) {
        self.commands.insert(cmd.name().to_string(), cmd);
    }

    pub fn set_alias(&mut self, name: String, target: Vec<String>) {
        self.aliases.insert(name, target);
    }

    pub fn set_function(&mut self, name: String, params: Vec<String>, body: Program) {
        self.functions.insert(name, UserFunction { params, body });
    }

    pub fn set_var(&mut self, name: String, value: Value, mutable: bool, span: Span) -> Result<(), ShellError> {
        if let Some(existing) = self.vars.get(&name) {
            if !existing.mutable {
                return Err(ShellError::new(
                    "VAR_IMMUTABLE",
                    format!("`{}` değişkeni değiştirilemez (immutable)", name),
                )
                .with_span(span)
                .with_help("Değiştirilebilir bir değişken tanımlamak için `let mut` kullanın."));
            }
        }
        self.vars.insert(name, Variable { value, mutable });
        Ok(())
    }

    pub fn get_var(&self, name: &str) -> Result<Value, ShellError> {
        if let Some(rest) = name.strip_prefix("env.") {
            return Ok(std::env::var(rest)
                .map(Value::String)
                .unwrap_or(Value::Nothing));
        }
        if name == "last_exit_code" {
            return Ok(Value::Int(self.last_exit_code as i64));
        }
        self.vars
            .get(name)
            .map(|v| v.value.clone())
            .ok_or_else(|| ShellError::new("VAR_NOT_FOUND", format!("Tanımsız değişken: `${}`", name)))
    }

    pub fn command_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.commands.keys().cloned().collect();
        for k in self.aliases.keys() {
            if !names.contains(k) {
                names.push(k.clone());
            }
        }
        for k in self.functions.keys() {
            if !names.contains(k) {
                names.push(k.clone());
            }
        }
        names.sort();
        names
    }
}
