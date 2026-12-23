//! Runs a compiled component on Wasmtime.

use crate::{
    build::fail,
    ecs::{EcsHost, Script},
    plugin::Program,
    report::{At, ScriptError, Stage},
    watchdog::{BUDGET, Watchdog},
};
use bevy::prelude::World;
use std::{path::Path, rc::Rc};
use wasmtime::{
    Config, Engine, Store, Trap, WasmBacktrace, WasmBacktraceDetails,
    component::{Component, HasSelf, Linker},
};

/// Wasmtime, and the watchdog all components share.
pub struct WasmEngine {
    pub engine: Engine,
    watchdog: Rc<Watchdog>,
}

impl WasmEngine {
    pub fn new() -> Self {
        let mut config = Config::new();
        config
            .wasm_backtrace_details(WasmBacktraceDetails::Enable)
            .epoch_interruption(true);
        let engine = Engine::new(&config).expect("this machine supports Wasmtime");
        let stopper = engine.clone();
        let watchdog = Rc::new(Watchdog::new(move || stopper.increment_epoch()));
        Self { engine, watchdog }
    }
}

pub struct WasmProgram {
    store: Store<EcsHost>,
    script: Script,
    watchdog: Rc<Watchdog>,
}

/// Lets the component run until the watchdog next moves the epoch.
fn watched<T>(
    watchdog: &Watchdog,
    store: &mut Store<EcsHost>,
    run: impl FnOnce(&mut Store<EcsHost>) -> wasmtime::Result<T>,
) -> wasmtime::Result<T> {
    store.set_epoch_deadline(1);
    watchdog.watch(|| run(store))
}

impl WasmProgram {
    pub fn start(
        path: &Path,
        component: &Component,
        wasm: &WasmEngine,
    ) -> Result<Self, ScriptError> {
        let mut linker = Linker::new(&wasm.engine);
        let mut store = Store::new(&wasm.engine, EcsHost::new());
        let watchdog = wasm.watchdog.clone();
        Script::add_to_linker::<_, HasSelf<_>>(&mut linker, |host| host)
            .and_then(|()| {
                watched(&watchdog, &mut store, |store| {
                    Script::instantiate(store, component, &linker)
                })
            })
            .map(|script| Self {
                store,
                script,
                watchdog,
            })
            .map_err(|error| described(path, Stage::Load, &error))
    }
}

impl Program for WasmProgram {
    fn tick(&mut self, path: &Path, world: &mut World, dt: f32) -> Result<(), ScriptError> {
        self.store.data_mut().enter(path, world);
        let result = watched(&self.watchdog, &mut self.store, |store| {
            self.script.call_tick(store, dt)
        });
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
    let message = match error.downcast_ref::<Trap>() {
        Some(Trap::Interrupt) => format!("ran for more than {BUDGET:?}"),
        _ => error.root_cause().to_string(),
    };
    fail(path, stage, at.unwrap_or(At::Unknown), message)
}
