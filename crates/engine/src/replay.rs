//! Replays: a game written down as its scene and what went into each tick, and played again from that. As ticks give the same
//! result each time, that is all of it, with what language models answered, which are not asked again: to find what went wrong in a game, or to see whether a change broke one.
//!
//! The file has a line of JSON for each tick in which something went in, written at once, so a crash leaves it whole. While
//! one is written or played no frame has two ticks, and each tick waits for what is else made beside the game.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use bevy::prelude::*;
use locus_protocol::{Binding, Command, CommandError, Id, Level, Replayed};
use serde::{Deserialize, Serialize};

use crate::edit::{History, Saved};
use crate::input::Held;
use crate::interface::Deed;
use crate::mind::worker::Heard;
use crate::mode::{self, Order};
use crate::saves::{self, Shelf};
use crate::scene::{self, file_error};
use crate::script::Project;
use crate::{TICK_HZ, action, execute, input, server, words};

/// Of the format.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Game {
        version: u32,
        scene: String,
        /// The player's own inputs.
        rebound: BTreeMap<String, Vec<Binding>>,
        /// That of the game's words.
        #[serde(default)]
        language: Option<String>,
    },
    Tick(Tick),
    End {
        ticks: u64,
        /// By entity, what tells two states of it apart.
        state: BTreeMap<Id, String>,
    },
}

/// What went into one tick.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tick {
    /// Counted from 1, also over a game that is loaded in between.
    number: u64,
    /// Carried out before it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    commands: Vec<Command>,
    /// Keys and buttons that went down, and up.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pressed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub pointer: Vec2,
    #[serde(skip_serializing_if = "is_zero")]
    pub wheel: Vec2,
    /// What the player did with the interface.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    interface: Vec<Deed>,
    /// How far down the inputs of gamepads and fingers are, from here on.
    #[serde(skip_serializing_if = "Option::is_none")]
    others: Option<BTreeMap<String, f32>>,
    /// What was heard of the answers of language models, by who gave them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    answers: Vec<(Id, Heard)>,
}

fn is_zero(motion: &Vec2) -> bool {
    *motion == Vec2::ZERO
}

pub struct End {
    ticks: u64,
    state: Option<BTreeMap<Id, String>>,
}

#[derive(Resource, Default)]
pub enum Tape {
    #[default]
    Off,
    Recording {
        file: File,
        /// The one to come.
        tick: Tick,
        others: BTreeMap<String, f32>,
        /// Where the player's saved games are.
        shelf: Shelf,
    },
    Playing {
        ticks: VecDeque<Tick>,
        /// How many are over.
        done: u64,
        others: BTreeMap<String, f32>,
        end: End,
        /// Somebody looks on, who is told how it ended.
        is_watched: bool,
        shelf: Shelf,
    },
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Tape>()
        .add_systems(Last, end.run_if(on_message::<AppExit>));
}

/// Whether each tick has to be the same every time, however long it takes.
pub fn is_on(world: &World) -> bool {
    !matches!(world.resource::<Tape>(), Tape::Off)
}

/// Whether a game is played from its file, which also has what models answered.
pub fn is_played(world: &World) -> bool {
    matches!(world.resource::<Tape>(), Tape::Playing { .. })
}

fn write(file: &mut File, line: &Line) -> std::io::Result<()> {
    let mut text = serde_json::to_string(line).expect("plain data");
    text.push('\n');
    file.write_all(text.as_bytes())
}

/// The state of the game, for comparing.
fn state(world: &mut World) -> Result<BTreeMap<Id, String>, String> {
    let [_, now] = saves::differing(world)?;
    let velocities = saves::velocities(world);
    let hash = |(id, saved): (Id, Option<Saved>)| {
        let all = format!("{saved:?} {:?}", velocities.get(&id));
        (id, blake3::hash(all.as_bytes()).to_hex()[..16].to_owned())
    };
    Ok(now.into_iter().map(hash).collect())
}

/// Starts a game that is the same every time, held before its first tick.
fn begin(world: &mut World) -> Result<(), CommandError> {
    input::let_go(world);
    mode::transition(world, Order::Pause)?;
    // Slower than it should be rather than two ticks in a frame.
    let tick = Duration::from_secs_f64(1.0 / TICK_HZ);
    world.resource_mut::<Time<Virtual>>().set_max_delta(tick);
    Ok(())
}

/// Gives the game an empty place for saved games, and here the player's.
fn own_shelf(world: &mut World) -> Shelf {
    std::mem::replace(
        &mut *world.resource_mut::<Shelf>(),
        Shelf::Memory(default()),
    )
}

fn refuse_unsaved(world: &World) -> Result<(), CommandError> {
    match world.resource::<History>().unsaved() {
        true => Err(CommandError::File(
            "the scene has changes that are not saved, and a replay is of its file: save it first"
                .into(),
        )),
        false => Ok(()),
    }
}

/// The `Record` command.
pub fn record(world: &mut World, path: &Path) -> Result<(), CommandError> {
    refuse_unsaved(world)?;
    let scene = saves::scene_name(world).ok_or(CommandError::NoPath)?;
    let language = words::current(world);
    let game = Line::Game {
        version: VERSION,
        scene,
        rebound: action::rebound(world).clone(),
        language: language.clone(),
    };
    let file = File::create(path).and_then(|mut file| {
        write(&mut file, &game)?;
        Ok(file)
    });
    let file = file.map_err(|error| file_error(path, error))?;
    begin(world)?;
    words::lend(world, language);
    let shelf = own_shelf(world);
    world.insert_resource(Tape::Recording {
        file,
        tick: Tick {
            number: 1,
            ..default()
        },
        others: default(),
        shelf,
    });
    Ok(())
}

/// The `Replay` command: the game, held before its first tick. Gives how many there are.
pub fn play(world: &mut World, path: &Path, is_watched: bool) -> Result<u32, CommandError> {
    refuse_unsaved(world)?;
    let wrong = |error: String| file_error(path, error);
    let text = fs::read_to_string(path).map_err(|error| wrong(error.to_string()))?;
    let mut lines = text.lines().enumerate().map(|(number, line)| {
        serde_json::from_str(line).map_err(|error| wrong(format!("line {}: {error}", number + 1)))
    });
    let (scene, rebound, language) = match lines.next().transpose()? {
        Some(Line::Game {
            version: VERSION,
            scene,
            rebound,
            language,
        }) => (scene, rebound, language),
        Some(Line::Game { version, .. }) => {
            return Err(wrong(format!(
                "its format is {version}, and this engine plays {VERSION}: record it again"
            )));
        }
        _ => return Err(wrong("it is no replay: `record` makes one".into())),
    };
    let mut ticks = VecDeque::new();
    let mut end = End {
        ticks: 0,
        state: None,
    };
    for line in lines {
        match line? {
            Line::Tick(tick) => {
                end.ticks = tick.number;
                ticks.push_back(tick);
            }
            Line::End { ticks, state } => {
                end = End {
                    ticks,
                    state: Some(state),
                }
            }
            Line::Game { .. } => return Err(wrong("it holds two games".into())),
        }
    }
    let count = u32::try_from(end.ticks).map_err(|_| wrong("it is too long".into()))?;
    if saves::scene_name(world).as_ref() != Some(&scene) {
        let path = world.resource::<Project>().0.join(&scene);
        scene::open(world, &path)?;
    }
    let shelf = own_shelf(world);
    // Before the game begins, which would else ask for its answers elsewhere.
    world.insert_resource(Tape::Playing {
        ticks,
        done: 0,
        others: default(),
        end,
        is_watched,
        shelf,
    });
    begin(world)?;
    action::borrow(world, rebound);
    words::lend(world, language);
    if is_watched {
        mode::transition(world, Order::Play)?;
    }
    Ok(count)
}

/// Writes a command down that goes into the running game.
pub fn note(world: &mut World, command: &Command) {
    if let Tape::Recording { tick, .. } = &mut *world.resource_mut::<Tape>() {
        tick.commands.push(command.clone());
    }
}

/// Before a tick: carries out the commands that were before it.
pub fn prompt(world: &mut World) {
    let Tape::Playing { ticks, done, .. } = &mut *world.resource_mut::<Tape>() else {
        return;
    };
    let next = ticks.front_mut().filter(|tick| tick.number == *done + 1);
    let commands = next.map_or_else(Vec::new, |tick| std::mem::take(&mut tick.commands));
    for command in commands {
        // One that fails now makes the end another, and that is told.
        execute::repeat(world, command);
    }
}

/// At the start of a tick, with what it is to hear of the answers of models: writes it down, or puts what is written in its
/// place.
pub fn listen(world: &mut World, answers: &mut Vec<(Id, Heard)>) {
    match &mut *world.resource_mut::<Tape>() {
        Tape::Off => {}
        Tape::Recording { tick, .. } => tick.answers.clone_from(answers),
        Tape::Playing { ticks, done, .. } => {
            let now = ticks.front_mut().filter(|tick| tick.number == *done + 1);
            *answers = now.map_or_else(Vec::new, |tick| std::mem::take(&mut tick.answers));
        }
    }
}

/// The same with what keys, buttons and the pointer did since the last one: writes it down, or puts what is
/// written in its place.
pub fn hear(world: &mut World, before: Held) {
    world.resource_scope(|world, mut tape: Mut<Tape>| match &mut *tape {
        Tape::Off => {}
        Tape::Recording { tick, .. } => input::note(world, tick),
        Tape::Playing { ticks, done, .. } => {
            let now = ticks.front().filter(|tick| tick.number == *done + 1);
            input::put(world, now.unwrap_or(&default()), before);
        }
    });
}

/// After `hear`: the same with what the player does with the interface, which lies elsewhere in another window.
pub fn handle(world: &mut World, deeds: &mut Vec<Deed>) {
    match &mut *world.resource_mut::<Tape>() {
        Tape::Off => {}
        Tape::Recording { tick, .. } => tick.interface.clone_from(deeds),
        Tape::Playing { ticks, done, .. } => {
            let now = ticks.front_mut().filter(|tick| tick.number == *done + 1);
            *deeds = now.map_or_else(Vec::new, |tick| std::mem::take(&mut tick.interface));
        }
    }
}

/// After that: the same with the inputs of gamepads and fingers. With that a tick has all that goes into it.
pub fn feel(world: &mut World, now: &mut BTreeMap<String, f32>) {
    let mut failed = None;
    match &mut *world.resource_mut::<Tape>() {
        Tape::Off => {}
        Tape::Recording {
            file, tick, others, ..
        } => {
            if now != others {
                others.clone_from(now);
                tick.others = Some(now.clone());
            }
            let number = tick.number + 1;
            let over = std::mem::replace(
                tick,
                Tick {
                    number,
                    ..default()
                },
            );
            let empty = Tick {
                number: over.number,
                ..default()
            };
            if over != empty {
                failed = write(file, &Line::Tick(over)).err();
            }
        }
        Tape::Playing {
            ticks,
            done,
            others,
            ..
        } => {
            *done += 1;
            if let Some(tick) = ticks.pop_front_if(|tick| tick.number == *done)
                && let Some(new) = tick.others
            {
                *others = new;
            }
            now.clone_from(others);
        }
    }
    if let Some(error) = failed {
        let text = format!("the game is no longer recorded: {error}");
        server::say(world, Level::Error, "replay", text);
        end(world);
    }
}

/// Ends a replay whose last tick is over, and says whether the game is as it was then.
pub fn compare(world: &mut World) -> Result<Replayed, CommandError> {
    let now = state(world).map_err(CommandError::File)?;
    let Tape::Playing { done, end, .. } = &mut *world.resource_mut::<Tape>() else {
        return Err(CommandError::File("the replay was ended".into()));
    };
    let (ticks, then) = (*done, end.state.take());
    let differs = then.as_ref().map_or_else(Vec::new, |then| {
        let mut ids: Vec<Id> = then.keys().chain(now.keys()).copied().collect();
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|id| then.get(id) != now.get(id));
        ids
    });
    self::end(world);
    Ok(Replayed {
        ticks,
        same: then.map(|_| differs.is_empty()),
        differs,
    })
}

/// Holds a replay that somebody watches when its last tick is over.
pub fn settle(world: &mut World) {
    match world.resource::<Tape>() {
        Tape::Playing {
            done,
            end,
            is_watched: true,
            ..
        } if *done >= end.ticks => {}
        _ => return,
    }
    let ended = mode::transition(world, Order::Pause).and_then(|()| compare(world));
    let (level, text) = match ended {
        Err(error) => (Level::Error, error.to_string()),
        Ok(Replayed { same: None, .. }) => (Level::Info, "over; its file has no end".into()),
        Ok(Replayed {
            same: Some(true), ..
        }) => (Level::Info, "over, and the same as it was".into()),
        Ok(Replayed { differs, .. }) => {
            let ids: Vec<u64> = differs.iter().take(10).map(|id| id.0).collect();
            let text = format!(
                "over, and otherwise than it was: {} entities, such as {ids:?}",
                differs.len()
            );
            (Level::Warn, text)
        }
    };
    server::say(world, level, "replay", text);
}

/// Before the scene is put back, or when a replay is over: writes the end down, and gives the player's own things back.
pub fn end(world: &mut World) {
    let state = match is_on(world) {
        true => state(world).unwrap_or_default(),
        false => return,
    };
    let kept = match std::mem::take(&mut *world.resource_mut::<Tape>()) {
        Tape::Off => return,
        Tape::Playing { shelf, .. } => {
            action::give_back(world);
            shelf
        }
        Tape::Recording {
            mut file,
            tick,
            shelf,
            ..
        } => {
            let ticks = tick.number - 1;
            if let Err(error) = write(&mut file, &Line::End { ticks, state }) {
                server::say(world, Level::Error, "replay", error.to_string());
            }
            shelf
        }
    };
    world.insert_resource(kept);
    words::lend(world, None);
    let usual = Time::<Virtual>::default().max_delta();
    world.resource_mut::<Time<Virtual>>().set_max_delta(usual);
}
