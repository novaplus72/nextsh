pub mod archive;
pub mod data;
pub mod fs;
pub mod git;
pub mod net;
pub mod sys;
pub mod wget;

use shell_core::ExecutionContext;

/// Registers all Phase 3 built-in tool modules into the given session context.
pub fn register_all(ctx: &mut ExecutionContext) {
    data::register(ctx);
    fs::register(ctx);
    git::register(ctx);
    wget::register(ctx);
    sys::register(ctx);
    net::register(ctx);
    archive::register(ctx);
}
