//! Hot-reloadable game scripts: one WIT interface to the ECS, a V8 host for TypeScript and
//! JavaScript, a Wasmtime host for Rust.

mod build;
mod ecs;
mod js;
mod plugin;
mod report;
mod wasm;
mod watchdog;

pub use plugin::ScriptPlugin;
pub use report::{At, ScriptError, ScriptEvent, ScriptLog, Stage};
