//! Saved games: what of a running game is otherwise than in its scene, by the name that the player or a script gives it. So a
//! save is small, and a newer version of the game, in which a wall has moved, shows the wall where it is now.
//!
//! What a script asks for while it runs is done after the tick, as the world can't be put in place of another below it.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use avian3d::prelude::{AngularVelocity, LinearVelocity};
use bevy::prelude::*;
use locus_protocol::{CommandError, Components, Id, Level, Mode, SavedGame};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::author::Authored;
use crate::cells::{self, Store};
use crate::edit::{self, Record, Records, Saved};
use crate::ids::Ids;
use crate::mind::worker::Question;
use crate::mode::{self, Game, Order};
use crate::scene::{self, SceneFile, file_error, write_whole};
use crate::script::{self, Project, own_files};
use crate::signal::{self, Call};
use crate::{action, effect, feet, instance, mind, server, sound};

/// Of the format. It grows when an older engine can't read what this one writes. That a component got a field, or is gone,
/// is no reason: each is checked as one from a command is.
const VERSION: u32 = 1;

const ENDING: &str = "save.json";

/// The functions of a script that keep what stands in no component: the first gives it, the second gets it back.
const SAVING: &str = "saving";
const LOADING: &str = "loading";

/// How an entity differs from the scene as it was before the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
enum Change {
    /// It is not there, or, of what an instance brings, again as in its own file.
    Gone,
    /// The game made it.
    New {
        parent: Option<Id>,
        components: Components,
    },
    Other {
        parent: Option<Id>,
        /// Only those that are otherwise.
        components: Components,
        without: Vec<String>,
    },
    /// Of an instance's making, with all that is otherwise than in its own file.
    Part {
        instance: Id,
        components: Components,
        without: Vec<String>,
    },
}

/// What a menu shows of a saved game. The rest of its file is not looked at.
#[derive(Serialize, Deserialize)]
struct Head {
    version: u32,
    /// Its scene, by its path in the project.
    scene: Option<String>,
    tick: u64,
    /// What the game said of it.
    about: Value,
}

#[derive(Serialize, Deserialize)]
struct Save {
    #[serde(flatten)]
    head: Head,
    /// The next new id.
    next: u64,
    /// Those of input.json that were turned on or off.
    contexts: BTreeMap<String, bool>,
    entities: BTreeMap<Id, Change>,
    /// Parts of instances that the game took away.
    lost: Vec<Id>,
    /// Of bodies: metres and radians a second.
    velocities: BTreeMap<Id, [Vec3; 2]>,
    /// Else all that stands on something would touch it anew.
    touching: Vec<(Id, Id)>,
    calls: Vec<Call>,
    /// Those that a language model has not answered yet, by whom it speaks for.
    questions: BTreeMap<Id, Question>,
    sounds: sound::Kept,
    /// Bones as they were before feet and the like moved them.
    #[serde(default)]
    unbent: feet::Kept,
    /// What scripts gave, by entity.
    scripts: BTreeMap<Id, Value>,
}

/// Where saved games are.
#[derive(Resource, Default)]
pub enum Shelf {
    /// In `saves`, beside the player's other files.
    #[default]
    Player,
    /// While a game is recorded or replayed, which must not depend on the player's own, nor touch them.
    Memory(BTreeMap<String, Vec<u8>>),
}

enum Asked {
    Save { name: String, about: Value },
    Load { name: String },
}

/// What scripts asked for in this tick.
#[derive(Resource, Default)]
struct Pending(Vec<Asked>);

/// What scripts are still to get back.
#[derive(Resource, Default)]
struct Kept(BTreeMap<Id, Value>);

pub fn plugin(app: &mut App) {
    app.init_resource::<Shelf>()
        .init_resource::<Pending>()
        .init_resource::<Kept>();
}

fn check_name(name: &str) -> Result<(), CommandError> {
    let fits = |c: char| c.is_alphanumeric() || " -_".contains(c);
    match name.trim() == name && (1..=60).contains(&name.len()) && name.chars().all(fits) {
        true => Ok(()),
        false => Err(CommandError::BadValue(
            "a saved game has a name of letters, digits, spaces, - and _, such as \"slot 1\""
                .into(),
        )),
    }
}

fn no_game(name: &str) -> CommandError {
    CommandError::File(format!(
        "there is no saved game {name:?}; `saved_games` lists them"
    ))
}

fn directory(world: &World) -> PathBuf {
    own_files(world).join("saves")
}

fn path(world: &World, name: &str) -> PathBuf {
    directory(world).join(format!("{name}.{ENDING}"))
}

fn read(world: &World, name: &str) -> Result<Vec<u8>, CommandError> {
    check_name(name)?;
    match world.resource::<Shelf>() {
        Shelf::Memory(games) => games.get(name).cloned().ok_or_else(|| no_game(name)),
        Shelf::Player => {
            let path = path(world, name);
            fs::read(&path).map_err(|error| match error.kind() {
                ErrorKind::NotFound => no_game(name),
                _ => file_error(&path, error),
            })
        }
    }
}

fn write(world: &mut World, name: &str, game: Vec<u8>) -> Result<(), CommandError> {
    let (directory, path) = (directory(world), path(world, name));
    match &mut *world.resource_mut::<Shelf>() {
        Shelf::Memory(games) => drop(games.insert(name.into(), game)),
        Shelf::Player => fs::create_dir_all(directory)
            .and_then(|()| write_whole(&path, game))
            .map_err(|error| file_error(&path, error))?,
    }
    Ok(())
}

/// The names of all, each with when it was saved, in seconds since 1970.
fn names(world: &World) -> BTreeMap<String, u64> {
    match world.resource::<Shelf>() {
        Shelf::Memory(games) => games.keys().map(|name| (name.clone(), 0)).collect(),
        Shelf::Player => {
            let files = fs::read_dir(directory(world))
                .into_iter()
                .flatten()
                .flatten();
            let game = |file: fs::DirEntry| {
                let name = file.file_name().into_string().ok()?;
                let name = name.strip_suffix(ENDING)?.strip_suffix('.')?.to_owned();
                let time = file.metadata().ok()?.modified().ok()?;
                let time = time.duration_since(UNIX_EPOCH).ok()?;
                Some((name, time.as_secs()))
            };
            files.filter_map(game).collect()
        }
    }
}

/// The `DeleteGame` command.
pub fn delete(world: &mut World, name: &str) -> Result<(), CommandError> {
    read(world, name)?;
    let path = path(world, name);
    match &mut *world.resource_mut::<Shelf>() {
        Shelf::Memory(games) => drop(games.remove(name)),
        Shelf::Player => fs::remove_file(&path).map_err(|error| file_error(&path, error))?,
    }
    Ok(())
}

/// The `SavedGames` command, the newest first.
pub fn list(world: &World) -> Vec<SavedGame> {
    let game = |(name, time): (String, u64)| {
        let head = read(world, &name).map_err(|error| error.to_string());
        let head = head.and_then(|game| parse::<Head>(&game));
        let (head, error) = match head {
            Ok(head) => (Some(head), None),
            Err(error) => (None, Some(error)),
        };
        SavedGame {
            name,
            time,
            tick: head.as_ref().map_or(0, |head| head.tick),
            scene: head.as_ref().and_then(|head| head.scene.clone()),
            about: head.map_or(Value::Null, |head| head.about),
            error,
        }
    };
    let mut games: Vec<SavedGame> = names(world).into_iter().map(game).collect();
    games.sort_by_key(|game| std::cmp::Reverse(game.time));
    games
}

/// Reads a saved game, or only its head.
fn parse<T: for<'a> Deserialize<'a>>(game: &[u8]) -> Result<T, String> {
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let broken = |error: serde_json::Error| format!("the saved game is broken: {error}");
    let Version { version } = serde_json::from_slice(game).map_err(broken)?;
    if version > VERSION {
        return Err(format!(
            "it was saved by a newer version of the engine: its format is {version}, and this one reads up to {VERSION}"
        ));
    }
    serde_json::from_slice(game).map_err(broken)
}

fn changes(before: &Records, now: &Records) -> BTreeMap<Id, Change> {
    let gone = before.keys().filter(|id| !now.contains_key(id));
    let mut changes: BTreeMap<Id, Change> = gone.map(|id| (*id, Change::Gone)).collect();
    for (id, saved) in now {
        let was = before.get(id).and_then(Option::as_ref);
        let change = match (saved, was) {
            (Some(saved), Some(was)) if saved == was => continue,
            (Some(Saved::Own(now)), Some(Saved::Own(was))) => Change::Other {
                parent: now.parent,
                components: (now.components.iter())
                    .filter(|(name, value)| was.components.get(*name) != Some(value))
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect(),
                without: (was.components.keys())
                    .filter(|name| !now.components.contains_key(*name))
                    .cloned()
                    .collect(),
            },
            (Some(Saved::Own(now)), _) => Change::New {
                parent: now.parent,
                components: now.components.clone(),
            },
            (
                Some(Saved::Changed {
                    instance,
                    components,
                    without,
                }),
                _,
            ) => Change::Part {
                instance: *instance,
                components: components.clone(),
                without: without.clone(),
            },
            (None, _) => Change::Gone,
        };
        changes.insert(*id, change);
    }
    changes
}

/// Puts changes into the records of the scene as it is now, which may be newer. What no longer fits it is left out.
fn patch(all: &mut Records, changes: BTreeMap<Id, Change>) {
    for (id, change) in changes {
        match change {
            Change::Gone => drop(all.remove(&id)),
            Change::New { parent, components } => {
                let record = Record { parent, components };
                all.insert(id, Some(Saved::Own(record)));
            }
            Change::Other {
                parent,
                components,
                without,
            } => {
                if let Some(Some(Saved::Own(record))) = all.get_mut(&id) {
                    record.parent = parent;
                    record.components.extend(components);
                    (record.components).retain(|name, _| !without.contains(name));
                }
            }
            Change::Part {
                instance,
                components,
                without,
            } => {
                let saved = Saved::Changed {
                    instance,
                    components,
                    without,
                };
                all.insert(id, Some(saved));
            }
        }
    }
}

/// Takes out what this engine does not know, and gives all else the form it has now. Says what was left out.
fn check(world: &World, changes: &mut BTreeMap<Id, Change>) -> Vec<String> {
    let kinds = world.resource::<Authored>();
    let registry = world.resource::<AppTypeRegistry>().read();
    let mut left = Vec::new();
    for (id, change) in changes {
        let (Change::New { components, .. }
        | Change::Other { components, .. }
        | Change::Part { components, .. }) = change
        else {
            continue;
        };
        components.retain(|name, value| {
            let kind = kinds.find(name);
            match kind.and_then(|kind| kind.normalise(&registry, value)) {
                Ok(normal) => {
                    *value = normal;
                    true
                }
                Err(error) => {
                    left.push(format!("the {name} of entity {}: {error}", id.0));
                    false
                }
            }
        });
    }
    left
}

/// The name of the open scene in the project.
pub fn scene_name(world: &World) -> Option<String> {
    let file = world.resource::<SceneFile>().0.as_ref()?;
    instance::name_in(&world.resource::<Project>().0, file)
}

/// The game as it is now, and as it was before its first tick: all but the cells that never changed.
pub fn differing(world: &mut World) -> Result<[Records; 2], String> {
    if world.resource::<Game>().mode() == Mode::Playing {
        mode::finish_easing(world);
    }
    let store = cells::store(world);
    let mut now = edit::read_all(world);
    let (before, cells) = world.resource::<Game>().before().expect("a game runs");
    let mut before = before.clone();
    let [new, old] = cells::unfold(world, &store, cells)?;
    now.extend(new);
    before.extend(old);
    Ok([before, now])
}

/// How fast the bodies are that are there.
pub fn velocities(world: &World) -> BTreeMap<Id, [Vec3; 2]> {
    let ids = world.resource::<Ids>();
    let velocity = |id: Id| {
        let entity = ids.whole(id)?;
        let linear = world.get::<LinearVelocity>(entity)?.0;
        let velocity = [linear, world.get::<AngularVelocity>(entity)?.0];
        (velocity != [Vec3::ZERO; 2]).then_some((id, velocity))
    };
    ids.all().into_iter().filter_map(velocity).collect()
}

/// The `SaveGame` command.
pub fn save(world: &mut World, name: &str, about: Value) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    if mode == Mode::Edit {
        return Err(CommandError::WrongMode(mode));
    }
    check_name(name)?;
    let mut scripts = world.resource::<Kept>().0.clone();
    for id in script::with_function(world, SAVING) {
        match script::ask(world, id, SAVING, Value::Null) {
            Ok(value) => drop(scripts.insert(id, value)),
            Err(error) => server::say(world, Level::Error, "saves", error),
        }
    }
    let [before, now] = differing(world).map_err(CommandError::File)?;
    let unbent = feet::keep(world);
    let ids = world.resource::<Ids>();
    let made = world.resource::<instance::Templates>().place(
        &edit::read_all(world),
        |_| None,
        |_, _| false,
    );
    let save = Save {
        head: Head {
            version: VERSION,
            scene: scene_name(world),
            tick: world.resource::<Game>().tick(),
            about,
        },
        next: ids.next,
        contexts: action::turned(world).clone(),
        entities: changes(&before, &now),
        lost: (made.into_keys())
            .filter(|id| ids.get(*id).is_none())
            .collect(),
        velocities: velocities(world),
        touching: signal::touching(world).to_vec(),
        calls: signal::to_come(world),
        questions: mind::open(world),
        sounds: sound::keep(world),
        unbent,
        scripts,
    };
    let game = serde_json::to_vec(&save).map_err(|error| CommandError::File(error.to_string()))?;
    write(world, name, game)
}

/// The `LoadGame` command. While editing it starts the game held, as Pause does.
pub fn load(world: &mut World, name: &str) -> Result<(), CommandError> {
    let game = read(world, name)?;
    let mut save: Save = parse(&game).map_err(CommandError::File)?;
    let scene = scene_name(world);
    if save.head.scene != scene {
        let of = |scene: &Option<String>| match scene {
            Some(scene) => scene.clone(),
            None => "a scene without a file".into(),
        };
        return Err(CommandError::File(format!(
            "{name:?} is of {}, and {} is open: open the other first",
            of(&save.head.scene),
            of(&scene)
        )));
    }
    let left = check(world, &mut save.entities);
    if world.resource::<Game>().mode() == Mode::Edit {
        mode::transition(world, Order::Pause)?;
    }
    let (before, cells) = world.resource::<Game>().before().expect("a game runs");
    let (before, cells): (Records, Store) = (before.clone(), cells.clone());
    let parents = save.entities.values().filter_map(|change| match change {
        Change::New { parent, .. } | Change::Other { parent, .. } => *parent,
        Change::Part { instance, .. } => Some(*instance),
        Change::Gone => None,
    });
    let named: Vec<Id> = (save.entities.keys().copied()).chain(parents).collect();
    let (records, cells) = cells::fold(world, &cells, before, &named, |all| {
        patch(all, save.entities);
    })
    .map_err(CommandError::File)?;
    scene::need(world, &records).map_err(CommandError::File)?;
    for text in left {
        let text = format!("{name}: {text}. That stays as in the scene");
        server::say(world, Level::Warn, "saves", text);
    }

    effect::end(world);
    mode::go_on_from(world, &records, cells, save.head.tick);
    script::begin(world);
    let mut ids = world.resource_mut::<Ids>();
    ids.next = ids.next.max(save.next);
    edit::apply(world, &save.lost.into_iter().map(|id| (id, None)).collect());
    for (id, [linear, angular]) in save.velocities {
        let entity = world.resource::<Ids>().whole(id);
        if let Some(entity) = entity
            && world.get::<LinearVelocity>(entity).is_some()
        {
            let velocity = (LinearVelocity(linear), AngularVelocity(angular));
            world.entity_mut(entity).insert(velocity);
        }
    }
    for (context, active) in save.contexts {
        // One that the game no longer has is no loss.
        let _ = action::use_context(world, &context, active);
    }
    signal::resume(world, save.touching, save.calls);
    mind::ask_again(world, save.questions);
    sound::go_on(world, save.sounds);
    feet::go_on(world, save.unbent);
    world.resource_mut::<Kept>().0 = save.scripts;
    Ok(())
}

/// For a script, which gets to know at once what it did wrong.
pub fn ask_to_save(world: &mut World, name: String, about: Value) -> Result<(), CommandError> {
    check_name(&name)?;
    (world.resource_mut::<Pending>().0).push(Asked::Save { name, about });
    Ok(())
}

pub fn ask_to_load(world: &mut World, name: String) -> Result<(), CommandError> {
    let asked = &world.resource::<Pending>().0;
    let is_coming = |asked: &Asked| matches!(asked, Asked::Save { name: new, .. } if *new == name);
    if !asked.iter().any(is_coming) {
        read(world, &name)?;
    }
    world.resource_mut::<Pending>().0.push(Asked::Load { name });
    Ok(())
}

/// After each tick: does what scripts asked for in it.
pub fn settle(world: &mut World) {
    for asked in std::mem::take(&mut world.resource_mut::<Pending>().0) {
        // The game has ended meanwhile.
        if world.resource::<Game>().mode() == Mode::Edit {
            return;
        }
        let done = match asked {
            Asked::Save { name, about } => save(world, &name, about),
            Asked::Load { name } => load(world, &name),
        };
        if let Err(error) = done {
            server::say(world, Level::Error, "saves", error.to_string());
        }
    }
}

/// Before the first tick after a load, when the scripts are built: gives them back what they kept.
pub fn give_back(world: &mut World) {
    if world.resource::<Kept>().0.is_empty() {
        return;
    }
    let able = script::with_function(world, LOADING);
    let mut kept = std::mem::take(&mut world.resource_mut::<Kept>().0);
    for id in able {
        if let Some(value) = kept.remove(&id)
            && let Err(error) = script::ask(world, id, LOADING, value)
        {
            server::say(world, Level::Error, "saves", error);
        }
    }
    // Of those in cells that are not there.
    kept.retain(|id, _| cells::away(world, *id).is_some());
    world.resource_mut::<Kept>().0 = kept;
}

/// For a game that ends.
pub fn forget(world: &mut World) {
    world.insert_resource(Pending::default());
    world.insert_resource(Kept::default());
}
