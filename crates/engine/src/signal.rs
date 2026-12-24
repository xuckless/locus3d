//! Signals, after Godot's: an entity says that something happened, and the functions its `Connections` name are called on
//! the scripts of other entities. Who hears whom is data in the scene.
//!
//! No signal is delivered at once. They wait in one line and are delivered in its order at the end of each tick, after the
//! physics (`script::deliver`), so that a playtest repeats. Who is called is settled when the signal is emitted: an entity
//! can still be heard that is gone by then.

use std::collections::{BTreeSet, VecDeque};

use avian3d::prelude::{ContactGraph, PhysicsSystems};
use bevy::prelude::*;
use locus_protocol::{CommandError, Components, Id, Level};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::character::Near;
use crate::ids::{Ids, owner};
use crate::instance::inner_id;
use crate::origin::Origin;
use crate::strike::{self, Strikes};
use crate::{effect, follow, script, senses, server, sound};

/// Where a signal happened, as the engine has it, if its data tell.
pub fn place(world: &World, data: &Value) -> Option<Vec3> {
    let place: [f32; 3] = serde_json::from_value(data.get("place")?.clone()).ok()?;
    Some(Vec3::from(place) - world.resource::<Origin>().0)
}

/// The engine's own signals. The data of the first two is the other's id.
const TOUCHED: &str = "touched";
const PARTED: &str = "parted";
/// Its data are the components the entity had, as it is gone when this is heard.
pub const REMOVED: &str = "removed";

/// How many calls the calls of one tick may lead to.
const MOST: usize = 10_000;

/// What is called when this entity emits a signal.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Connections(pub Vec<Connection>);

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Connection {
    /// "touched", "struck", "parted", "removed", "ended" of a Sound, or a name that scripts and commands emit.
    pub signal: String,
    /// The id of the entity whose script has the function.
    pub target: u64,
    pub function: String,
}

/// A function that is to be called.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Call {
    pub from: Id,
    pub signal: String,
    pub target: Id,
    pub function: String,
    /// JSON.
    pub data: String,
    /// The call, of those in `Signals::made`, that emitted the signal.
    #[serde(skip)]
    cause: Option<usize>,
}

impl Call {
    /// Of a function that is asked for its answer, by a Behaviour of the same entity.
    pub fn question(of: Id, function: &str, data: &Value) -> Self {
        Self {
            from: of,
            signal: String::new(),
            target: of,
            function: function.into(),
            data: data.to_string(),
            cause: None,
        }
    }
}

#[derive(Resource, Default)]
pub struct Signals {
    waiting: VecDeque<Call>,
    /// To be tried in the next tick.
    later: Vec<Call>,
    /// To entities whose cells are not there, until they are.
    away: Vec<Call>,
    /// The calls of this tick. The last one is running.
    made: Vec<Call>,
    /// How many of them have a cause.
    caused: usize,
    /// The pairs that touched at the end of the last tick, the lower id first.
    touching: Vec<(Id, Id)>,
    /// What went wrong in this game. A broken connection would else be told in every tick.
    told: BTreeSet<String>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Signals>().init_resource::<Strikes>();
    app.add_systems(
        FixedPostUpdate,
        // Before the end of the tick is taken for what is drawn, which is in FixedLast.
        // The camera first, so that a function that is called finds it where this tick leaves it.
        (
            follow::follow,
            touch,
            strike::strike,
            senses::notice,
            script::deliver,
        )
            .chain()
            .after(PhysicsSystems::Last),
    );
}

/// An instance's file names entities by its own ids; these are the ones they have where it stands.
pub fn move_targets(components: &mut Components, instance: Id) {
    map_targets(components, |target| inner_id(instance, target));
}

/// Gives every entity that these components name another id.
pub fn map_targets(components: &mut Components, mut to: impl FnMut(Id) -> Id) {
    let mut change = |target: &mut Value| {
        *target = json!(to(Id(target.as_u64().expect("normalised"))));
    };
    let connections = components.get_mut("Connections");
    let connections = connections.and_then(Value::as_array_mut);
    for connection in connections.into_iter().flatten() {
        change(&mut connection["target"]);
    }
    if let Some(follow) = components.get_mut("Follow") {
        change(&mut follow["target"]);
    }
    let shots = components.get_mut("Shots");
    let shots = shots.and_then(|shots| shots["list"].as_array_mut());
    for shot in shots.into_iter().flatten() {
        change(&mut shot["camera"]);
    }
    let timeline = components.get_mut("Timeline");
    let tracks = timeline.and_then(|timeline| timeline["tracks"].as_array_mut());
    for track in tracks.into_iter().flatten() {
        change(&mut track["entity"]);
    }
    let navigator = components.get_mut("Navigator");
    if let Some(goal) = navigator.and_then(|navigator| navigator.pointer_mut("/goal/Entity")) {
        change(goal);
    }
    let behaviour = components.get_mut("Behaviour");
    let marks = behaviour.and_then(|behaviour| behaviour["marks"].as_object_mut());
    let marks = marks
        .into_iter()
        .flatten()
        .filter_map(|(_, all)| all.as_array_mut());
    for mark in marks.flatten() {
        change(mark);
    }
    let mut shown = Vec::new();
    for (name, component) in components.iter_mut() {
        match name.as_str() {
            "Bar" => shown.push(&mut component["value"]),
            "Label" => {
                let with = component["with"].as_object_mut();
                shown.extend(with.into_iter().flatten().map(|(_, worth)| worth));
            }
            _ => {}
        }
    }
    for of in (shown.into_iter()).filter_map(|worth| worth.pointer_mut("/Of/entity")) {
        // 0 is one above it, whichever that is.
        if *of != 0 {
            change(of);
        }
    }
}

/// Puts the calls in line that a signal of an entity leads to. `data` is only asked for if there are any.
pub fn emit(
    world: &mut World,
    from: Id,
    signal: &str,
    data: impl FnOnce(&World) -> Value,
) -> Result<(), CommandError> {
    let entity = world.resource::<Ids>().get(from);
    let Some(entity) = entity.ok_or(CommandError::NoEntity(from))?.whole() else {
        return Ok(());
    };
    let connections = world.get::<Connections>(entity).into_iter();
    let heard: Vec<Connection> = (connections.flat_map(|connections| &connections.0))
        .filter(|connection| connection.signal == signal)
        .cloned()
        .collect();
    let plays = sound::waits(world, entity, signal) || effect::waits(world, entity, signal);
    if heard.is_empty() && !plays {
        return Ok(());
    }
    let data = data(world);
    if plays {
        sound::hears(world, entity, signal, &data);
        effect::hears(world, entity, signal, &data);
    }
    let data = data.to_string();
    let mut signals = world.resource_mut::<Signals>();
    let cause = signals.made.len().checked_sub(1);
    let calls = heard.into_iter().map(|connection| Call {
        from,
        signal: connection.signal,
        target: Id(connection.target),
        function: connection.function,
        data: data.clone(),
        cause,
    });
    signals.waiting.extend(calls);
    Ok(())
}

/// The pairs that touched at the end of the last tick, the lower id first.
pub fn touching(world: &World) -> &[(Id, Id)] {
    &world.resource::<Signals>().touching
}

/// The calls that later ticks make, between two of them.
pub fn to_come(world: &World) -> Vec<Call> {
    let Signals {
        waiting,
        later,
        away,
        ..
    } = world.resource();
    waiting.iter().chain(later).chain(away).cloned().collect()
}

/// For a saved game that goes on.
pub fn resume(world: &mut World, touching: Vec<(Id, Id)>, calls: Vec<Call>) {
    world.insert_resource(Signals {
        waiting: calls.into(),
        touching,
        ..default()
    });
}

/// Emits what bodies do to each other. An entity's parts, such as a model's, are one with it.
fn touch(world: &mut World) {
    let mut characters = world.query::<(Entity, &Near)>();
    let near: Vec<(Entity, Entity)> = (characters.iter(world))
        .flat_map(|(character, near)| near.0.iter().map(move |body| (character, *body)))
        .collect();
    let contacts = world.resource::<ContactGraph>();
    let touching = contacts
        .iter_active_touching()
        .chain(contacts.iter_sleeping_touching());
    let mut now: Vec<(Id, Id)> = touching
        .map(|pair| {
            (
                pair.body1.unwrap_or(pair.collider1),
                pair.body2.unwrap_or(pair.collider2),
            )
        })
        .chain(near)
        .filter_map(|(one, two)| {
            let (one, two) = (owner(world, one)?, owner(world, two)?);
            (one != two).then_some((one.min(two), one.max(two)))
        })
        .collect();
    now.sort_unstable();
    now.dedup();
    let before = std::mem::replace(&mut world.resource_mut::<Signals>().touching, now.clone());
    for (signal, these, others) in [(PARTED, &before, &now), (TOUCHED, &now, &before)] {
        for (one, two) in these {
            if others.binary_search(&(*one, *two)).is_err() {
                for (from, other) in [(*one, *two), (*two, *one)] {
                    // One that is gone has parted, and has nobody left to tell.
                    let _ = emit(world, from, signal, |_| json!(other));
                }
            }
        }
    }
}

/// The next call of this tick. A loop ends here.
pub fn next(world: &mut World) -> Option<Call> {
    let mut signals = world.resource_mut::<Signals>();
    let Some(call) = signals.waiting.pop_front() else {
        let away = std::mem::take(&mut signals.away);
        let ids = world.resource::<Ids>();
        let (come, away) = away
            .into_iter()
            .partition(|call| ids.get(call.target).is_some());
        let mut signals = world.resource_mut::<Signals>();
        signals.away = away;
        signals.later.extend::<Vec<Call>>(come);
        let Signals { waiting, later, .. } = &mut *signals;
        waiting.extend(later.drain(..).map(|call| Call {
            cause: None,
            ..call
        }));
        signals.made.clear();
        signals.caused = 0;
        return None;
    };
    signals.caused += usize::from(call.cause.is_some());
    signals.made.push(call.clone());
    if signals.caused <= MOST {
        return Some(call);
    }
    signals.waiting.clear();
    let text = format!(
        "signals that lead to signals made more than {MOST} calls in one tick; the rest are dropped: {}",
        chain(&signals.made)
    );
    tell(world, text);
    next(world)
}

/// For a call whose script is not built yet.
pub fn postpone(world: &mut World, call: Call) {
    world.resource_mut::<Signals>().later.push(call);
}

/// For a call of an entity whose cell is not there.
pub fn keep(world: &mut World, call: Call) {
    world.resource_mut::<Signals>().away.push(call);
}

/// Reports what is wrong with the signals of this game, once.
pub fn tell(world: &mut World, text: String) {
    if world.resource_mut::<Signals>().told.insert(text.clone()) {
        server::say(world, Level::Error, "signals", text);
    }
}

/// The calls that led to the last one, back to where they repeat.
fn chain(made: &[Call]) -> String {
    /// Enough to see where it comes from when nothing repeats.
    const SHOWN: usize = 8;
    let same = |a: &Call, b: &Call| {
        (a.from, &a.signal, a.target, &a.function) == (b.from, &b.signal, b.target, &b.function)
    };
    let last = made.last().expect("only asked in a call");
    let causes = std::iter::successors(Some(last), |call| Some(&made[call.cause?]));
    let mut chain: Vec<&Call> = causes.collect();
    let turn = chain.iter().skip(1).position(|call| same(call, last));
    chain.truncate(turn.map_or(SHOWN, |turn| turn + 2));
    chain.reverse();
    let steps: Vec<String> = chain.iter().map(|call| call.to_string()).collect();
    steps.join(", then ")
}

impl std::fmt::Display for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Self {
            from,
            signal,
            target,
            function,
            ..
        } = self;
        write!(
            f,
            "{signal:?} of entity {} calls {function} of entity {}",
            from.0, target.0
        )
    }
}
