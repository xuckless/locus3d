//! Runs a compiled component on Wasmtime.

use crate::{
    build::fail,
    ecs::{EcsHost, Script},
    plugin::Program,
    report::{At, ScriptError, Stage},
};
use bevy::prelude::World;
use std::path::Path;
use wasmtime::{
    Config, Engine, Store, WasmBacktrace, WasmBacktraceDetails,
    component::{Component, HasSelf, Linker},
};

pub fn engine() -> Engine {
    let mut config = Config::new();
    config.wasm_backtrace_details(WasmBacktraceDetails::Enable);
    Engine::new(&config).expect("this machine supports Wasmtime")
}

pub struct WasmProgram {
    store: Store<EcsHost>,
    script: Script,
}

impl WasmProgram {
    pub fn start(path: &Path, component: &Component) -> Result<Self, ScriptError> {
        let engine = component.engine();
        let mut linker = Linker::new(engine);
        let mut store = Store::new(engine, EcsHost::new(path.to_owned()));
        Script::add_to_linker::<_, HasSelf<_>>(&mut linker, |host| host)
            .and_then(|()| Script::instantiate(&mut store, component, &linker))
            .map(|script| Self { store, script })
            .map_err(|error| described(path, Stage::Load, &error))
    }
}

impl Program for WasmProgram {
    fn tick(&mut self, path: &Path, world: &mut World, dt: f32) -> Result<(), ScriptError> {
        self.store.data_mut().enter(world);
        let result = self.script.call_tick(&mut self.store, dt);
        self.store.data_mut().leave(world);
        result.map_err(|error| described(path, Stage::Tick, &error))
    }
}

/// The innermost frame inside the script itself, skipping std and the bindings.
fn described(path: &Path, stage: Stage, error: &wasmtime::Error) -> ScriptError {
    let at = error
        .downcast_ref::<WasmBacktrace>()
        .into_iter()
        .flat_map(|trace| trace.frames())
        .flat_map(|frame| frame.symbols())
        .find(|symbol| symbol.file().is_some_and(|file| Path::new(file) == path))
        .and_then(|symbol| {
            Some(At::Line {
                line: symbol.line()?,
                column: symbol.column(),
            })
        });
    fail(
        path,
        stage,
        at.unwrap_or(At::Unknown),
        error.root_cause().to_string(),
    )
}
