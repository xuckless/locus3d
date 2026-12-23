//! Runs a compiled component on Wasmtime.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use bevy::prelude::World;
use locus_protocol::{Level, ScriptError};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Config, Engine, Store, Trap, WasmBacktrace, WasmBacktraceDetails};

use super::Program;
use super::host::{Host, Script};
use super::watchdog::{BUDGET, Watchdog};

/// Wasmtime, and the watchdog all components share.
pub struct Wasm {
    pub engine: Engine,
    watchdog: Rc<Watchdog>,
}

impl Default for Wasm {
    fn default() -> Self {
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
    /// As the compiler was given it, so that a trap's frames can be told to be the script's.
    path: PathBuf,
    store: Store<Host>,
    script: Script,
    watchdog: Rc<Watchdog>,
}

/// Lets the component run until the watchdog next moves the epoch.
fn watched<T>(
    watchdog: &Watchdog,
    store: &mut Store<Host>,
    run: impl FnOnce(&mut Store<Host>) -> wasmtime::Result<T>,
) -> wasmtime::Result<T> {
    store.set_epoch_deadline(1);
    watchdog.watch(|| run(store))
}

impl WasmProgram {
    pub fn start(path: &Path, component: &Component, wasm: &Wasm) -> Result<Self, ScriptError> {
        let mut linker = Linker::new(&wasm.engine);
        let mut store = Store::new(&wasm.engine, Host::new());
        let watchdog = wasm.watchdog.clone();
        let script =
            Script::add_to_linker::<_, HasSelf<_>>(&mut linker, |host| host).and_then(|()| {
                watched(&watchdog, &mut store, |store| {
                    Script::instantiate(store, component, &linker)
                })
            });
        match script {
            Ok(script) => Ok(Self {
                path: path.into(),
                store,
                script,
                watchdog,
            }),
            Err(error) => Err(described(path, &error, None)),
        }
    }
}

impl Program for WasmProgram {
    fn tick(&mut self, world: &mut World, mine: &[u64], dt: f32) -> Result<(), ScriptError> {
        self.store.data_mut().enter(world);
        let result = watched(&self.watchdog, &mut self.store, |store| {
            self.script.call_tick(store, mine, dt)
        });
        let host = self.store.data_mut();
        host.leave(world);
        result.map_err(|error| {
            // A panic says why, and then traps, which says where.
            let panic = error.downcast_ref::<Trap>() == Some(&Trap::UnreachableCodeReached);
            let last = host
                .said
                .pop_if(|(level, _)| panic && *level == Level::Error);
            described(&self.path, &error, last.map(|(_, text)| text))
        })
    }

    fn said(&mut self) -> Vec<(Level, String)> {
        std::mem::take(&mut self.store.data_mut().said)
    }
}

/// Placed at the innermost frame inside the script itself, skipping std and the bindings.
fn described(path: &Path, error: &wasmtime::Error, panic: Option<String>) -> ScriptError {
    let trace = error.downcast_ref::<WasmBacktrace>();
    let frames = trace.into_iter().flat_map(|trace| trace.frames());
    let place = frames
        .flat_map(|frame| frame.symbols())
        .find(|symbol| symbol.file().is_some_and(|file| Path::new(file) == path));
    let text = match (panic, error.downcast_ref::<Trap>()) {
        (Some(panic), _) => panic,
        (None, Some(Trap::Interrupt)) => format!("ran for more than {BUDGET:?}"),
        (None, _) => error.root_cause().to_string(),
    };
    ScriptError {
        line: place.as_ref().and_then(|symbol| symbol.line()),
        column: place.as_ref().and_then(|symbol| symbol.column()),
        text,
    }
}
