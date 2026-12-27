use shell_core::{Command, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::sync::Arc;

/// Registers the built-in `edit` command (and `editor` alias command) in `nextsh`.
pub fn register(ctx: &mut ExecutionContext) {
    ctx.register_command(Arc::new(EditCmd { name: "edit" }));
    ctx.register_command(Arc::new(EditCmd { name: "editor" }));
}

struct EditCmd {
    name: &'static str,
}

impl Command for EditCmd {
    fn name(&self) -> &str {
        self.name
    }

    fn description(&self) -> &str {
        "Yerleşik modern metin editörünü açar (syntax highlighting, arama, undo/redo)"
    }

    fn signature(&self) -> Signature {
        Signature {
            usage: format!("{} [dosya]", self.name),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }

    fn run(
        &self,
        _ctx: &mut ExecutionContext,
        call: &EvaluatedCall,
        _input: PipelineData,
    ) -> Result<PipelineData, ShellError> {
        let path_arg = call.arg_string(0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            crate::terminal::run_terminal_editor(path_arg.as_deref().map(Path::new)).map_err(
                |e| ShellError::new("EDITOR_FAILED", format!("Editör hatası: {}", e)).with_span(call.span),
            )?;
            Ok(PipelineData::Empty)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path_arg;
            Err(ShellError::new(
                "EDITOR_WASI_MODE",
                "WASI hedefinde etkileşimli terminal yerine `shell_editor::WasiEditor` API'sini kullanın",
            )
            .with_span(call.span))
        }
    }
}
