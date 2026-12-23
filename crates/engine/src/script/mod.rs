//! Scripts: TypeScript, JavaScript and Rust files that move entities, built and reloaded while the engine runs.
//!
//! A file is in use while an entity carries a `Script` that names it. In Edit it is only built and started once to see
//! whether it can be. Every game starts it afresh, so nothing of an earlier run lives on in it. A tick waits until each
//! file in use has been built for the first time; later versions replace the running one when they are ready.

mod build;
mod host;
mod js;
mod js_values;
pub mod typings;
mod wasm;
mod watchdog;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component as Part, Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use bevy::prelude::*;
use locus_protocol::{Id, Level, Mode, Script as Listed, ScriptError, ScriptState};

pub use host::wit::input::Moment;

use crate::ids::{Ids, SceneId};
use crate::mode::Game;
use crate::{execute, server};
use build::{Artifact, LANGUAGES, unplaced};
use wasm::Wasm;

/// A script that runs once every tick, for all entities that name its file. By its path in the project, such as
/// "scripts/player.ts".
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Script {
    pub file: String,
}

/// Where the project is: scripts and assets are named from here.
#[derive(Resource, Clone, Debug)]
pub struct Project(pub PathBuf);

/// A started script, whatever runs it.
trait Program {
    fn tick(&mut self, world: &mut World, mine: &[u64], dt: f32) -> Result<(), ScriptError>;
    /// Takes what it said since the last time.
    fn said(&mut self) -> Vec<(Level, String)>;
}

enum Build {
    Going(Receiver<Result<Artifact, ScriptError>>),
    Done(Result<Artifact, ScriptError>),
}

enum Run {
    /// Not since this game began, or there is no game.
    Never,
    Running(Box<dyn Program>),
    /// A tick failed. A component that trapped must not be entered again, so both hosts wait for a new version.
    Failed(ScriptError),
}

struct File {
    /// What it held when the last build began, or why it can't be read.
    source: Result<String, String>,
    build: Build,
    run: Run,
}

#[derive(Default)]
struct Scripts {
    files: BTreeMap<String, File>,
    wasm: Wasm,
}

/// Whether the clock stands still until the scripts are built.
#[derive(Resource, Default)]
pub struct Waiting(pub bool);

pub fn check_script(script: &mut Script) -> Result<(), String> {
    let path = Path::new(&script.file);
    let inside = path
        .components()
        .all(|part| matches!(part, Part::Normal(_)));
    let extension = path.extension().and_then(|extension| extension.to_str());
    let known = LANGUAGES.map(|(extension, _)| extension);
    let fits = inside && extension.is_some_and(|extension| known.contains(&extension));
    // None yet: someone is about to choose it.
    if script.file.is_empty() || fits {
        return Ok(());
    }
    Err(format!(
        "a script is a path inside the project, such as \"scripts/player.ts\", and ends in one of {known:?}"
    ))
}

pub fn plugin(app: &mut App) {
    app.init_non_send::<Scripts>()
        .init_resource::<Waiting>()
        .add_systems(PreUpdate, watch.after(execute::work))
        .add_systems(FixedUpdate, tick);
}

/// Once a frame, after the commands and before the ticks.
fn watch(world: &mut World) {
    refresh(world);
    let waits = world.resource::<Game>().mode() == Mode::Playing && !built(world);
    world.resource_mut::<Waiting>().0 = waits;
}

/// The files in use, by path, each with the entities that name it, lowest id first.
fn used(world: &mut World) -> BTreeMap<String, Vec<Id>> {
    let mut found: BTreeMap<&str, Vec<Id>> = BTreeMap::new();
    let mut scripts = world.query::<(&SceneId, &Script)>();
    for (id, script) in scripts.iter(world) {
        if !script.file.is_empty() {
            found.entry(&script.file).or_default().push(id.0);
        }
    }
    let sorted = |(file, mut ids): (&str, Vec<Id>)| {
        ids.sort_unstable();
        (file.to_owned(), ids)
    };
    found.into_iter().map(sorted).collect()
}

/// Lets a function have the scripts and the world.
fn with<T>(world: &mut World, run: impl FnOnce(&mut World, &mut Scripts) -> T) -> T {
    let mut scripts = world
        .remove_non_send::<Scripts>()
        .expect("put back after every use");
    let result = run(world, &mut scripts);
    world.insert_non_send(scripts);
    result
}

impl File {
    fn new(project: &Path, file: &str, engine: &wasmtime::Engine) -> Self {
        let mut new = Self {
            source: Ok(String::new()),
            build: Build::Done(Err(unplaced("not built yet"))),
            run: Run::Never,
        };
        new.rebuild(project, file, read(project, file), engine);
        new
    }

    fn rebuild(
        &mut self,
        project: &Path,
        file: &str,
        source: Result<String, String>,
        engine: &wasmtime::Engine,
    ) {
        self.source = source.clone();
        let (done, result) = channel();
        match source {
            Err(error) => {
                let _ = done.send(Err(unplaced(error)));
            }
            Ok(source) => {
                let (project, file, engine) = (project.to_owned(), file.to_owned(), engine.clone());
                thread::spawn(move || {
                    let extension = file.rsplit('.').next().unwrap_or_default();
                    let language = LANGUAGES.iter().find(|(name, _)| *name == extension);
                    let (_, build) = language.expect("check_script lets no other in");
                    // Nobody waits any more when the engine is ending.
                    let _ = done.send(build(&project, &file, source, &engine));
                });
            }
        }
        self.build = Build::Going(result);
    }

    /// Takes a finished build: it is started, to see whether that works, and in a game it runs from here on.
    fn finish(
        &mut self,
        project: &Path,
        file: &str,
        wasm: &Wasm,
        mode: Mode,
    ) -> Vec<(Level, String)> {
        let Build::Going(result) = &self.build else {
            return Vec::new();
        };
        let result = match result.try_recv() {
            Err(TryRecvError::Empty) => return Vec::new(),
            Err(TryRecvError::Disconnected) => Err(unplaced("the compiler crashed on this file")),
            Ok(result) => result,
        };
        let started = result.and_then(|artifact| {
            let program = artifact.start(project, file, wasm)?;
            Ok((artifact, program))
        });
        let mut said = Vec::new();
        self.build = Build::Done(match started {
            Ok((artifact, mut program)) => {
                let first = program.said();
                if mode != Mode::Edit {
                    if !matches!(self.run, Run::Never) {
                        said.push((Level::Info, "reloaded".into()));
                    }
                    said.extend(first);
                    self.run = Run::Running(program);
                }
                Ok(artifact)
            }
            Err(error) => {
                said.push((Level::Error, placed(file, &error)));
                Err(error)
            }
        });
        said
    }
}

/// The way compilers write it, which terminals and editors make a link of.
fn placed(file: &str, error: &ScriptError) -> String {
    let numbers = [error.line, error.column].into_iter().flatten();
    let place: String = numbers.map(|number| format!(":{number}")).collect();
    format!("{file}{place}: {}", error.text)
}

fn read(project: &Path, file: &str) -> Result<String, String> {
    fs::read_to_string(project.join(file)).map_err(|error| format!("can't be read: {error}"))
}

fn say(world: &World, file: &str, said: Vec<(Level, String)>) {
    for (level, text) in said {
        server::say(world, level, file, text);
    }
}

/// Reads the files, builds those that changed and takes the builds that are done.
fn refresh(world: &mut World) {
    let used = used(world);
    let Project(project) = world.resource::<Project>().clone();
    let mode = world.resource::<Game>().mode();
    with(world, |world, Scripts { files, wasm }| {
        // In a game a file may be out of use for a while, as when no bullet flies, and must not start afresh for it.
        if mode == Mode::Edit {
            files.retain(|file, _| used.contains_key(file));
        }
        for file in used.keys() {
            files
                .entry(file.clone())
                .or_insert_with(|| File::new(&project, file, &wasm.engine));
        }
        for (name, file) in files {
            say(world, name, file.finish(&project, name, wasm, mode));
            // Comparing whole files is exact, and cheap for the few and small ones that scripts are.
            if let Build::Done(_) = file.build {
                let source = read(&project, name);
                if source != file.source {
                    file.rebuild(&project, name, source, &wasm.engine);
                }
            }
        }
    });
}

/// Whether `fits` is true of every file in use.
fn all(world: &mut World, fits: fn(&File) -> bool) -> bool {
    let used = used(world);
    let scripts = world.non_send::<Scripts>();
    (used.keys()).all(|file| scripts.files.get(file).is_some_and(fits))
}

/// Whether the next tick can run: a new version of a running script is not waited for.
pub fn built(world: &mut World) -> bool {
    all(world, |file| {
        !matches!((&file.build, &file.run), (Build::Going(_), Run::Never))
    })
}

/// Whether `list` knows about the files as they are now.
pub fn checked(world: &mut World) -> bool {
    refresh(world);
    all(world, |file| matches!(file.build, Build::Done(_)))
}

/// The `Scripts` command.
pub fn list(world: &mut World) -> Vec<Listed> {
    let used = used(world);
    let scripts = world.non_send::<Scripts>();
    let row = |(file, entities)| {
        let File { build, run, .. } = &scripts.files[&file];
        let newest = match build {
            Build::Done(Err(error)) => Some(error),
            _ => None,
        };
        let (state, error) = match (run, newest) {
            (Run::Running(_), error) => (ScriptState::Running, error),
            (Run::Failed(error), newest) => (ScriptState::Failed, newest.or(Some(error))),
            (Run::Never, Some(error)) => (ScriptState::Failed, Some(error)),
            (Run::Never, None) => (ScriptState::Ready, None),
        };
        Listed {
            file,
            entities,
            state,
            error: error.cloned(),
        }
    };
    used.into_iter().map(row).collect()
}

/// For a game that has just begun: the files as they are now, and nothing of an earlier run.
pub fn begin(world: &mut World) {
    end(world);
    refresh(world);
}

/// For a game that has just ended.
pub fn end(world: &mut World) {
    for file in world.non_send_mut::<Scripts>().files.values_mut() {
        file.run = Run::Never;
    }
}

/// Runs every script in use once.
fn tick(world: &mut World) {
    let used = used(world);
    let dt = world.resource::<Time>().delta_secs();
    let Project(project) = world.resource::<Project>().clone();
    with(world, |world, Scripts { files, wasm }| {
        for (name, ids) in used {
            // One that came into use in the middle of a frame is not there yet.
            let Some(file) = files.get_mut(&name) else {
                continue;
            };
            if let (Run::Never, Build::Done(Ok(artifact))) = (&file.run, &file.build) {
                file.run = match artifact.start(&project, &name, wasm) {
                    Ok(program) => Run::Running(program),
                    Err(error) => {
                        say(world, &name, vec![(Level::Error, placed(&name, &error))]);
                        Run::Failed(error)
                    }
                };
            }
            let Run::Running(program) = &mut file.run else {
                continue;
            };
            // The scripts before it may have taken some away.
            let still = |id: &Id| {
                let entity = world.resource::<Ids>().get(*id)?;
                let script = world.get::<Script>(entity)?;
                (script.file == name).then_some(id.0)
            };
            let mine: Vec<u64> = ids.iter().filter_map(still).collect();
            if mine.is_empty() {
                continue;
            }
            let result = program.tick(world, &mine, dt);
            let mut said = program.said();
            if let Err(error) = result {
                said.push((Level::Error, placed(&name, &error)));
                file.run = Run::Failed(error);
            }
            say(world, &name, said);
        }
    });
}
