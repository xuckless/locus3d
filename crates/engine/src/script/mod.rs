//! Scripts: TypeScript, JavaScript and Rust files that move entities, built and reloaded while the engine runs.
//!
//! A file is in use while an entity carries a `Script` that names it. In Edit it is only built and started once to see
//! whether it can be. Every game starts it afresh, so nothing of an earlier run lives on in it. A tick waits until each
//! file in use has been built for the first time; later versions replace the running one when they are ready.

mod build;
#[cfg(feature = "tools")]
mod compile;
mod host;
#[cfg_attr(target_os = "android", path = "no_js.rs")]
mod js;
#[cfg(not(target_os = "android"))]
mod js_values;
pub mod typings;
mod wasm;
mod watchdog;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component as Part, Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use locus_protocol::{
    CommandError, Connection, Id, Level, Mode, Script as Listed, ScriptError, ScriptState,
};
use serde_json::Value;

pub use host::wit::input::Moment;

use crate::ids::{Ids, SceneId};
use crate::mode::Game;
use crate::signal::{self, Call, Connections, Signals};
use crate::strike::Strikes;
use crate::{cells, execute, model, nav, replay, server, terrain, trust};
pub use build::LANGUAGES;
use build::{Artifact, unplaced};
#[cfg(feature = "tools")]
pub use compile::pack;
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

/// Where the player's own files are, of a finished game: saved games and inputs. Without it they are in the project.
#[derive(Resource)]
pub struct Own(pub PathBuf);

pub fn own_files(world: &World) -> &Path {
    let own = world.get_resource::<Own>().map(|Own(own)| own);
    own.unwrap_or(&world.resource::<Project>().0)
}

/// What went wrong, and in which file when that is not the script's own but one that it imports.
#[derive(Clone, Debug)]
pub struct Failure {
    pub at: Option<String>,
    pub error: ScriptError,
}

impl From<ScriptError> for Failure {
    fn from(error: ScriptError) -> Self {
        Self { at: None, error }
    }
}

/// The files a script is made of, by path, each with what it held or why it can't be read.
pub type Sources = BTreeMap<String, Result<Vec<u8>, String>>;

/// A started script, whatever runs it.
trait Program {
    fn tick(&mut self, world: &mut World, mine: &[u64], dt: f32) -> Result<(), Failure>;
    /// The functions that signals can call.
    fn functions(&self) -> &[String];
    /// Calls one of them and gives its answer.
    fn receive(&mut self, world: &mut World, call: &Call) -> Result<Value, Failure>;
    /// Takes what it said since the last time.
    fn said(&mut self) -> Vec<(Level, String)>;
}

enum Build {
    Going(Receiver<Result<Artifact, ScriptError>>),
    /// With the functions that signals can call.
    Done(Result<(Artifact, Vec<String>), Failure>),
}

enum Run {
    /// Not since this game began, or there is no game.
    Never,
    Running(Box<dyn Program>),
    /// A tick failed. A component that trapped must not be entered again, so both hosts wait for a new version.
    Failed(Failure),
}

struct File {
    /// What the files of the last build held: the script itself, and all that it imports.
    source: Sources,
    /// The files at the last look, and the frame that first found them so. A change counts when it is still there in a
    /// later frame: some editors empty a file and then write it.
    seen: (Sources, u32),
    build: Build,
    run: Run,
}

#[derive(Default)]
struct Scripts {
    files: BTreeMap<String, File>,
    wasm: Wasm,
}

/// Whether the clock stands still until the scripts are built and the models loaded.
#[derive(Resource, Default)]
pub struct Waiting(pub bool);

/// Whether a path leads to somewhere below where it starts.
pub fn inside(path: &Path) -> bool {
    path.components()
        .all(|part| matches!(part, Part::Normal(_)))
}

pub fn check_script(script: &mut Script) -> Result<(), String> {
    let path = Path::new(&script.file);
    let extension = path.extension().and_then(|extension| extension.to_str());
    let known = LANGUAGES.map(|(extension, _)| extension);
    let fits = inside(path) && extension.is_some_and(|extension| known.contains(&extension));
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
    replay::prompt(world);
    refresh(world);
    let waits = world.resource::<Game>().mode() == Mode::Playing && !ready(world);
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
    fn new(project: &Path, file: &str, engine: &wasmtime::Engine, is_trusted: bool) -> Self {
        let mut new = Self {
            source: Sources::new(),
            seen: (Sources::new(), 0),
            build: Build::Done(Err(unplaced("not built yet").into())),
            run: Run::Never,
        };
        new.rebuild(project, file, read(project, file), engine, is_trusted);
        new
    }

    fn rebuild(
        &mut self,
        project: &Path,
        file: &str,
        source: Result<Vec<u8>, String>,
        engine: &wasmtime::Engine,
        is_trusted: bool,
    ) {
        self.source = Sources::from([(file.to_owned(), source.clone())]);
        self.seen.0 = self.source.clone();
        let (done, result) = channel();
        match source {
            Err(error) => {
                let _ = done.send(Err(unplaced(error)));
            }
            Ok(_) if !is_trusted => {
                let _ = done.send(Err(unplaced(trust::REFUSED)));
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
        let started = result.map_err(Failure::from).and_then(|artifact| {
            let program = artifact.start(project, file, wasm, &mut self.source)?;
            Ok((artifact, program))
        });
        // Starting it read what it imports.
        self.seen.0 = self.source.clone();
        let mut said = Vec::new();
        self.build = Build::Done(match started {
            Ok((artifact, mut program)) => {
                let first = program.said();
                let functions = program.functions().to_vec();
                if mode != Mode::Edit {
                    if !matches!(self.run, Run::Never) {
                        said.push((Level::Info, "reloaded".into()));
                    }
                    said.extend(first);
                    self.run = Run::Running(program);
                }
                Ok((artifact, functions))
            }
            Err(failure) => {
                said.push((Level::Error, failure.placed(file)));
                Err(failure)
            }
        });
        said
    }

    /// Whether it is built from what the file holds now.
    fn is_current(&self) -> bool {
        matches!(self.build, Build::Done(_)) && self.seen.0 == self.source
    }

    /// Whether the next tick waits for it: a new version of a running script is not waited for.
    fn is_awaited(&self) -> bool {
        matches!(self.run, Run::Never) && !self.is_current()
    }

    /// Those that signals can call, if it could be started.
    fn functions(&self) -> Option<&[String]> {
        match (&self.run, &self.build) {
            (Run::Running(program), _) => Some(program.functions()),
            (_, Build::Done(Ok((_, functions)))) => Some(functions),
            _ => None,
        }
    }

    /// Runs something of the script, which is started first if it has not been in this game. One that fails stands still
    /// from then on.
    fn run(
        &mut self,
        world: &mut World,
        name: &str,
        wasm: &Wasm,
        run: impl FnOnce(&mut dyn Program, &mut World) -> Result<(), Failure>,
    ) {
        if let (Run::Never, Build::Done(Ok((artifact, _)))) = (&self.run, &self.build) {
            let Project(project) = world.resource();
            self.run = match artifact.start(project, name, wasm, &mut self.source) {
                Ok(program) => Run::Running(program),
                Err(failure) => {
                    say(world, name, vec![(Level::Error, failure.placed(name))]);
                    Run::Failed(failure)
                }
            };
        }
        let Run::Running(program) = &mut self.run else {
            return;
        };
        let result = run(&mut **program, world);
        let mut said = program.said();
        if let Err(failure) = result {
            said.push((Level::Error, failure.placed(name)));
            self.run = Run::Failed(failure);
        }
        say(world, name, said);
    }
}

/// The way compilers write it, which terminals and editors make a link of.
pub fn placed(file: &str, error: &ScriptError) -> String {
    let numbers = [error.line, error.column].into_iter().flatten();
    let place: String = numbers.map(|number| format!(":{number}")).collect();
    format!("{file}{place}: {}", error.text)
}

impl Failure {
    fn placed(&self, script: &str) -> String {
        placed(self.at.as_deref().unwrap_or(script), &self.error)
    }
}

pub fn read(project: &Path, file: &str) -> Result<Vec<u8>, String> {
    fs::read(project.join(file)).map_err(|error| format!("can't be read: {error}"))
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
    let FrameCount(frame) = *world.resource();
    let is_trusted = trust::is_given(world);
    with(world, |world, Scripts { files, wasm }| {
        // In a game a file may be out of use for a while, as when no bullet flies, and must not start afresh for it.
        if mode == Mode::Edit {
            files.retain(|file, _| used.contains_key(file));
        }
        for file in used.keys() {
            files
                .entry(file.clone())
                .or_insert_with(|| File::new(&project, file, &wasm.engine, is_trusted));
        }
        for (name, file) in files {
            say(world, name, file.finish(&project, name, wasm, mode));
            // Comparing whole files is exact, and cheap for the few and small ones that scripts are.
            if let Build::Done(_) = file.build {
                let now = file.source.keys();
                let now: Sources = now
                    .map(|used| (used.clone(), read(&project, used)))
                    .collect();
                if now != file.seen.0 {
                    file.seen = (now, frame);
                } else if now != file.source && frame != file.seen.1 {
                    let own = now[name].clone();
                    file.rebuild(&project, name, own, &wasm.engine, is_trusted);
                }
            }
        }
    });
}

/// For a project that is allowed only now.
pub fn build_anew(world: &mut World) {
    world.non_send_mut::<Scripts>().files.clear();
}

/// Whether `fits` is true of every file in use.
fn all(world: &mut World, fits: fn(&File) -> bool) -> bool {
    let used = used(world);
    let scripts = world.non_send::<Scripts>();
    (used.keys()).all(|file| scripts.files.get(file).is_some_and(fits))
}

/// Whether the next tick can run: it needs the scripts, and the models for the bodies made of their meshes.
pub fn ready(world: &mut World) -> bool {
    model::settle(world)
        && terrain::settle(world)
        && all(world, |file| !file.is_awaited())
        && nav::settle(world)
}

/// Whether `list` knows about the files as they are now.
pub fn checked(world: &mut World) -> bool {
    refresh(world);
    all(world, File::is_current)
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
        let (state, failure) = match (run, newest) {
            (Run::Running(_), newest) => (ScriptState::Running, newest),
            (Run::Failed(failure), newest) => (ScriptState::Failed, newest.or(Some(failure))),
            (Run::Never, Some(failure)) => (ScriptState::Failed, Some(failure)),
            (Run::Never, None) => (ScriptState::Ready, None),
        };
        Listed {
            file,
            entities,
            state,
            error: failure.map(|failure| failure.error.clone()),
            at: failure.and_then(|failure| failure.at.clone()),
        }
    };
    used.into_iter().map(row).collect()
}

/// The `Connections` command.
pub fn connections(world: &mut World) -> Vec<Connection> {
    with(world, |world, scripts| {
        let mut emitters = world.query::<(&SceneId, &Connections)>();
        let mut all: Vec<Connection> = emitters
            .iter(world)
            .flat_map(|(id, connections)| connections.0.iter().map(move |to| (id.0, to)))
            .map(|(from, to)| Connection {
                from,
                signal: to.signal.clone(),
                target: Id(to.target),
                function: to.function.clone(),
                error: trouble(world, scripts, Id(to.target), &to.function),
            })
            .collect();
        // Those of one entity stay in its order.
        all.sort_by_key(|connection| connection.from);
        all
    })
}

fn script_of(world: &World, id: Id) -> Option<&str> {
    let script = world.get::<Script>(world.resource::<Ids>().whole(id)?)?;
    (!script.file.is_empty()).then_some(&script.file)
}

/// Why a signal can't call a function of an entity.
fn trouble(world: &World, scripts: &Scripts, target: Id, function: &str) -> Option<String> {
    if cells::away(world, target).is_some() {
        return None;
    }
    if world.resource::<Ids>().get(target).is_none() {
        return Some(CommandError::NoEntity(target).to_string());
    }
    let Some(file) = script_of(world, target) else {
        return Some(format!("entity {} has no Script", target.0));
    };
    match scripts.files.get(file).and_then(File::functions) {
        None => Some(format!("{file} does not run; `scripts` says why")),
        Some(known) if known.iter().any(|known| known == function) => None,
        Some(known) => Some(format!(
            "{file} exports no function {function:?} for signals; it has {known:?}"
        )),
    }
}

/// At the end of a tick: calls the functions that the signals since the last one lead to.
pub fn deliver(world: &mut World) {
    with(world, |world, scripts| {
        while let Some(call) = signal::next(world) {
            if cells::away(world, call.target).is_some() {
                signal::keep(world, call);
                continue;
            }
            let name = script_of(world, call.target).map(str::to_owned);
            if let Some(name) = &name
                && scripts.files.get(name).is_none_or(File::is_awaited)
            {
                signal::postpone(world, call);
                continue;
            }
            if let Some(trouble) = trouble(world, scripts, call.target, &call.function) {
                signal::tell(world, format!("{call}: {trouble}"));
                continue;
            }
            let name = name.expect("without one there is trouble");
            let file = scripts.files.get_mut(&name).expect("asked above");
            file.run(world, &name, &scripts.wasm, |program, world| {
                program.receive(world, &call).map(drop)
            });
        }
    });
}

/// Calls a function of an entity's script for its answer.
pub fn ask(world: &mut World, id: Id, function: &str, data: Value) -> Result<Value, String> {
    with(world, |world, scripts| {
        if let Some(trouble) = trouble(world, scripts, id, function) {
            return Err(trouble);
        }
        let name = script_of(world, id).expect("without one there is trouble");
        let name = name.to_owned();
        let file = scripts.files.get_mut(&name).expect("asked above");
        let (call, mut answer) = (Call::question(id, function, &data), None);
        file.run(world, &name, &scripts.wasm, |program, world| {
            answer = Some(program.receive(world, &call)?);
            Ok(())
        });
        answer.ok_or_else(|| format!("{name} has failed; `scripts` says why"))
    })
}

/// The entities that are there and whose script has a function, lowest id first.
pub fn with_function(world: &mut World, function: &str) -> Vec<Id> {
    let used = used(world);
    let scripts = world.non_send::<Scripts>();
    let has = |file: &String| {
        let functions = scripts.files.get(file).and_then(File::functions);
        functions.is_some_and(|known| known.iter().any(|known| known == function))
    };
    let mut ids: Vec<Id> = (used.into_iter())
        .filter(|(file, _)| has(file))
        .flat_map(|(_, ids)| ids)
        .collect();
    ids.sort_unstable();
    ids
}

/// Why a function of an entity's script can't be called.
pub fn lacks(world: &World, id: Id, function: &str) -> Option<String> {
    trouble(world, world.non_send::<Scripts>(), id, function)
}

/// For a game that has just begun: the files as they are now, and nothing of an earlier run.
pub fn begin(world: &mut World) {
    end(world);
    refresh(world);
}

/// For a game that has just ended.
pub fn end(world: &mut World) {
    world.insert_resource(Signals::default());
    world.insert_resource(Strikes::default());
    for file in world.non_send_mut::<Scripts>().files.values_mut() {
        file.run = Run::Never;
    }
}

/// Runs every script in use once.
pub fn tick(world: &mut World) {
    let used = used(world);
    let dt = world.resource::<Time>().delta_secs();
    with(world, |world, Scripts { files, wasm }| {
        for (name, ids) in used {
            // One that came into use in the middle of a frame is not there yet.
            let Some(file) = files.get_mut(&name) else {
                continue;
            };
            // The scripts before it may have taken some away.
            let still = |id: &Id| script_of(world, *id) == Some(&name);
            let mine: Vec<u64> = (ids.iter().filter(|id| still(id))).map(|id| id.0).collect();
            if !mine.is_empty() {
                file.run(world, &name, wasm, |program, world| {
                    program.tick(world, &mine, dt)
                });
            }
        }
    });
}
