//! The Bevy plugin: watches script sources, rebuilds them off the main thread, swaps a new version
//! in only once it has started, and calls `tick` in `FixedUpdate`.

use crate::{
    build::{Artifact, build},
    js::{JsEngine, SharedJs},
    report::{ScriptError, ScriptEvent, ScriptLog},
    wasm::WasmEngine,
};
use bevy::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    thread,
};

/// A started script, whatever runs it.
pub trait Program {
    fn tick(&mut self, path: &Path, world: &mut World, dt: f32) -> Result<(), ScriptError>;
}

/// Runs the given script files.
pub struct ScriptPlugin(pub Vec<PathBuf>);

impl Plugin for ScriptPlugin {
    fn build(&self, app: &mut App) {
        let scripts = self.0.iter().map(|path| Script {
            path: path.clone(),
            source: None,
            build: Build::Idle,
            state: State::Empty,
        });
        let scripts = Scripts {
            engines: Engines {
                js: JsEngine::shared(),
                wasm: WasmEngine::new(),
            },
            scripts: scripts.collect(),
        };
        app.init_resource::<ScriptLog>()
            .insert_non_send(scripts)
            .add_systems(PreUpdate, reload)
            .add_systems(FixedUpdate, tick);
    }
}

pub struct Engines {
    pub js: SharedJs,
    pub wasm: WasmEngine,
}

struct Scripts {
    engines: Engines,
    scripts: Vec<Script>,
}

struct Script {
    path: PathBuf,
    /// The source the last build started from.
    source: Option<String>,
    build: Build,
    state: State,
}

enum Build {
    Idle,
    Running(Receiver<Result<Artifact, ScriptError>>),
}

enum State {
    /// Nothing has started yet.
    Empty,
    Running(Box<dyn Program>),
    /// `tick` failed. A trapped component must not be entered again, so both hosts wait for a
    /// new version.
    Faulted,
}

fn reload(world: &mut World) {
    let mut log = Vec::new();
    let Scripts { engines, scripts } = &mut *world.non_send_mut::<Scripts>();
    for script in scripts {
        match &script.build {
            // Comparing whole files is exact and cheap at this size; the engine proper should
            // listen to Bevy's asset watcher instead.
            Build::Idle => {
                let Ok(source) = fs::read_to_string(&script.path) else {
                    continue;
                };
                if script.source.as_ref() != Some(&source) {
                    script.source = Some(source.clone());
                    let (path, engine) = (script.path.clone(), engines.wasm.engine.clone());
                    let (done, result) = channel();
                    thread::spawn(move || done.send(build(&path, source, &engine)));
                    script.build = Build::Running(result);
                }
            }
            Build::Running(result) => {
                let Ok(result) = result.try_recv() else {
                    continue;
                };
                script.build = Build::Idle;
                match result.and_then(|artifact| artifact.start(&script.path, engines)) {
                    Ok(program) => {
                        script.state = State::Running(program);
                        log.push(ScriptEvent::Loaded(script.path.clone()));
                    }
                    Err(error) => log.push(ScriptEvent::Failed(error)),
                }
            }
        }
    }
    world.resource_mut::<ScriptLog>().0.extend(log);
}

fn tick(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    // Out of the world while they run, since each script gets the whole world.
    let mut scripts = world
        .remove_non_send::<Scripts>()
        .expect("the plugin inserted it");
    for script in &mut scripts.scripts {
        if let State::Running(program) = &mut script.state
            && let Err(error) = program.tick(&script.path, world, dt)
        {
            script.state = State::Faulted;
            world
                .resource_mut::<ScriptLog>()
                .0
                .push(ScriptEvent::Failed(error));
        }
    }
    world.insert_non_send(scripts);
}
