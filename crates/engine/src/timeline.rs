//! What moves and changes over time by keys: doors, lifts, lights, cameras and all else that has a field, together and to the
//! tick. Where a timeline is follows from its ticks alone. While editing, a moment of it can be looked at, as a pose can.

use avian3d::prelude::{AngularVelocity, LinearVelocity, RigidBody};
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use locus_protocol::{CommandError, Id, Mode};
use serde_json::{Value, json};

use crate::author::{Authored, Kind};
use crate::edit::{self, Gesture};
use crate::ids::{Ids, SceneId};
use crate::mode::Game;
use crate::{TICK_HZ, animation, bones, cameras, gizmo, origin, signal};

/// Changes fields of entities by keys while the game runs, such as a door's Transform or a light's intensity. It emits each
/// mark by its name when it comes to it, and "ended" at the end, unless it is looped. What it moves stays where the last key
/// has it. A Kinematic body goes by its velocity, and carries who stands on it.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Timeline {
    /// A script turns it on to begin. The engine turns it off at the end.
    pub playing: bool,
    pub looped: bool,
    pub tracks: Vec<Track>,
    pub marks: Vec<Mark>,
}

/// One field of an entity over time.
#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Track {
    /// The id of an entity.
    pub entity: u64,
    pub component: String,
    /// The field, such as "translation" or "translation.x".
    pub path: String,
    /// Before the first and after the last the field stays as they have it.
    pub keys: Vec<Key>,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Key {
    pub seconds: f32,
    pub value: Worth,
    pub ease: Ease,
}

/// What a field is at a key.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Worth {
    /// All numbers of the field, in their order: three of a place, four of a rotation.
    Numbers(Vec<f32>),
    /// Such as the name of an Animation. It changes at the key.
    Text(String),
    Is(bool),
}

impl Default for Worth {
    fn default() -> Self {
        Self::Numbers(Vec::new())
    }
}

/// How numbers go from a key to the next one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Ease {
    /// Through all keys without a halt, but still where it turns back, begins and ends.
    #[default]
    Smooth,
    Linear,
    /// Not at all until the next one.
    Hold,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Mark {
    pub seconds: f32,
    /// The signal that it emits.
    pub name: String,
}

/// How far a `Timeline` is. The engine puts it beside it while it plays.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Passed {
    pub ticks: u32,
}

pub fn check_timeline(timeline: &mut Timeline) -> Result<(), String> {
    let keys = (timeline.tracks.iter()).flat_map(|track| track.keys.iter().map(|key| key.seconds));
    let mut seconds = keys.chain(timeline.marks.iter().map(|mark| mark.seconds));
    if !seconds.all(|seconds| (0.0..=MOST).contains(&seconds)) {
        return Err(format!(
            "a key and a mark have their `seconds` from 0 to {MOST}"
        ));
    }
    for track in &mut timeline.tracks {
        track.keys.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    }
    timeline
        .marks
        .sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    Ok(())
}

/// An hour, in seconds.
const MOST: f32 = 3600.0;

/// Whether the tracks fit what the entities are that are there, by their components.
pub fn check(
    kinds: &Authored,
    registry: &TypeRegistry,
    timeline: &Value,
    of: impl Fn(Id, &str) -> Option<Value>,
) -> Result<(), CommandError> {
    let kind = kinds.find("Timeline")?;
    let timeline = kind.read(registry, timeline)?;
    let timeline = timeline.downcast_ref::<Timeline>().expect("its own type");
    for track in &timeline.tracks {
        let kind = kinds.find(&track.component)?;
        let Some(now) = of(Id(track.entity), kind.name) else {
            continue;
        };
        for key in &track.keys {
            let field = kind.get(registry, &now, &track.path)?;
            kind.set(registry, &now, &track.path, &fill(&field, &key.value)?)?;
        }
    }
    Ok(())
}

/// The numbers in a field's JSON, in their order.
fn numbers(json: &mut Value) -> Vec<&mut Value> {
    match json {
        Value::Number(_) => vec![json],
        Value::Array(items) => items.iter_mut().flat_map(numbers).collect(),
        Value::Object(fields) => fields.values_mut().flat_map(numbers).collect(),
        _ => Vec::new(),
    }
}

/// The JSON of a field with what a key says in it.
fn fill(now: &Value, worth: &Worth) -> Result<Value, CommandError> {
    let misfit = || {
        let expected = worth_of(now).map(|worth| format!("; expected something like {worth:?}"));
        CommandError::BadValue(format!(
            "{worth:?} is not for a field like {now}{}",
            expected.unwrap_or_default()
        ))
    };
    match (worth, now) {
        (Worth::Text(text), Value::String(_)) => Ok(json!(text)),
        (Worth::Is(is), Value::Bool(_)) => Ok(json!(is)),
        (Worth::Numbers(given), _) => {
            let mut new = now.clone();
            let places = numbers(&mut new);
            if places.len() != given.len() || given.is_empty() {
                return Err(misfit());
            }
            for (place, number) in places.into_iter().zip(given) {
                *place = match place.is_f64() {
                    true => json!(number),
                    false => json!(number.round() as i64),
                };
            }
            Ok(new)
        }
        _ => Err(misfit()),
    }
}

/// What a key says for a field as it is.
fn worth_of(now: &Value) -> Option<Worth> {
    Some(match now {
        Value::String(text) => Worth::Text(text.clone()),
        Value::Bool(is) => Worth::Is(*is),
        _ => {
            let mut now = now.clone();
            let numbers = numbers(&mut now).into_iter();
            let numbers: Vec<f32> = numbers.filter_map(|n| Some(n.as_f64()? as f32)).collect();
            (!numbers.is_empty()).then_some(Worth::Numbers(numbers))?
        }
    })
}

impl Track {
    fn is(&self, entity: Id, component: &str, path: &str) -> bool {
        self.entity == entity.0 && self.component == component && self.path == path
    }

    fn is_turn(&self) -> bool {
        self.component == TRANSFORM && self.path == "rotation"
    }

    fn at(&self, seconds: f32) -> Option<Worth> {
        let next = self.keys.partition_point(|key| key.seconds <= seconds);
        let last = next.checked_sub(1).and_then(|last| self.keys.get(last));
        let (Some(from), Some(to)) = (last, self.keys.get(next)) else {
            return Some(last.or(self.keys.first())?.value.clone());
        };
        let (Worth::Numbers(a), Worth::Numbers(b)) = (&from.value, &to.value) else {
            return Some(from.value.clone());
        };
        if from.ease == Ease::Hold || a.len() != b.len() {
            return Some(from.value.clone());
        }
        let long = to.seconds - from.seconds;
        let part = (seconds - from.seconds) / long;
        // Both signs of a rotation are the same one: that which is nearer.
        let turned = |of: &[f32], near: &[f32]| -> f32 {
            let along: f32 = of.iter().zip(near).map(|(a, b)| a * b).sum();
            if self.is_turn() && along < 0.0 {
                -1.0
            } else {
                1.0
            }
        };
        let sign = turned(b, a);
        let beside = |key: Option<&Key>, near: &[f32], sign: f32| {
            let key = key?;
            let Worth::Numbers(numbers) = &key.value else {
                return None;
            };
            let sign = sign * turned(numbers, near);
            let numbers: Vec<f32> = numbers.iter().map(|number| number * sign).collect();
            (numbers.len() == a.len()).then_some((key.seconds, numbers))
        };
        let before = beside(next.checked_sub(2).map(|index| &self.keys[index]), a, 1.0);
        let after = beside(self.keys.get(next + 1), b, sign);
        let number = |index: usize| {
            let (a, b) = (a[index], b[index] * sign);
            if from.ease == Ease::Linear {
                return a + (b - a) * part;
            }
            let slope = (b - a) / long;
            let of =
                |other: &Option<(f32, Vec<f32>)>| other.as_ref().map(|(at, n)| (*at, n[index]));
            let goes = of(&before).map(|(at, was)| {
                through(
                    (a - was) / (from.seconds - at),
                    from.seconds - at,
                    slope,
                    long,
                )
            });
            let comes = of(&after).map(|(at, then)| {
                through(slope, long, (then - b) / (at - to.seconds), at - to.seconds)
            });
            let (goes, comes) = (goes.unwrap_or(0.0) * long, comes.unwrap_or(0.0) * long);
            let (p, pp, ppp) = (part, part * part, part * part * part);
            a * (2.0 * ppp - 3.0 * pp + 1.0)
                + goes * (ppp - 2.0 * pp + p)
                + b * (3.0 * pp - 2.0 * ppp)
                + comes * (ppp - pp)
        };
        let mut numbers: Vec<f32> = (0..a.len()).map(number).collect();
        if self.is_turn() && numbers.len() == 4 {
            numbers = Quat::from_slice(&numbers).normalize().to_array().into();
        }
        Some(Worth::Numbers(numbers))
    }
}

/// How fast a number goes through a key between two ways, each by its slope and how long it takes: the harmonic mean of Fritsch
/// and Butland, by which it never goes further than its keys.
fn through(one: f32, long: f32, other: f32, longer: f32) -> f32 {
    if one * other <= 0.0 {
        return 0.0;
    }
    let (w, v) = (2.0 * longer + long, longer + 2.0 * long);
    (w + v) / (w / one + v / other)
}

const TRANSFORM: &str = "Transform";
/// The fields of a place, as `parts` has them.
const PLACE: [&str; 3] = ["translation", "rotation", "scale"];

fn parts(place: &Transform) -> [Vec<f32>; 3] {
    [
        place.translation.to_array().into(),
        place.rotation.to_array().into(),
        place.scale.to_array().into(),
    ]
}

/// A moment of a timeline to look at while editing. It is in the world only from late in a frame until the next one begins, so
/// that no command, snapshot or file can hold it.
#[derive(Resource, Default)]
pub struct Shown {
    at: Option<(Id, f32)>,
    /// What it covers.
    before: Vec<Covered>,
    /// Grows with every other moment.
    pub changes: u64,
}

enum Covered {
    /// By itself, as it can't come apart in JSON.
    Place(Entity, Transform),
    Other(Entity, String, Value),
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Shown>()
        .add_systems(First, take_off)
        .add_systems(
            PostUpdate,
            put_on
                .after(gizmo::follow)
                .before(animation::pose::put_on)
                .before(cameras::choose)
                .before(TransformSystems::Propagate),
        )
        // So that an animation that it names plays from this very tick.
        .add_systems(FixedPreUpdate, play.before(animation::play));
}

/// Works with a component by its name, as JSON.
fn with_kind<T>(
    world: &mut World,
    component: &str,
    act: impl FnOnce(&mut World, &Kind, &TypeRegistry) -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    world
        .resource_scope(|world, kinds: Mut<Authored>| act(world, kinds.find(component)?, &registry))
}

/// A component of an entity, with its places in the world.
fn capture(
    world: &World,
    entity: Entity,
    kind: &Kind,
    registry: &TypeRegistry,
) -> Result<Value, CommandError> {
    let now = kind.capture(registry, world.entity(entity));
    let now = now.ok_or_else(|| CommandError::NoComponent(kind.name.into()))?;
    Ok(origin::seen(world, entity, kind.name, now))
}

/// Puts what a track says into the world, and answers with what was there.
fn apply(
    world: &mut World,
    entity: Entity,
    track: &Track,
    worth: &Worth,
) -> Result<Value, CommandError> {
    with_kind(world, &track.component, |world, kind, registry| {
        let now = capture(world, entity, kind, registry)?;
        let field = fill(&kind.get(registry, &now, &track.path)?, worth)?;
        let new = kind.set(registry, &now, &track.path, &field)?;
        if new != now {
            kind.put(registry, world, entity, &new)?;
        }
        Ok(now)
    })
}

/// Shows a moment, or the scene again as it is.
pub fn show(world: &mut World, id: Id, seconds: Option<f32>) -> Result<(), CommandError> {
    timeline(world, id)?;
    if seconds.is_some_and(|seconds| !(0.0..=MOST).contains(&seconds)) {
        return Err(CommandError::BadValue(format!(
            "`seconds` is from 0 to {MOST}"
        )));
    }
    let mut shown = world.resource_mut::<Shown>();
    shown.changes += 1;
    shown.at = seconds.map(|seconds| (id, seconds));
    Ok(())
}

fn timeline(world: &World, id: Id) -> Result<(Entity, &Timeline), CommandError> {
    let entity = world.resource::<Ids>().get(id);
    let entity = entity.ok_or(CommandError::NoEntity(id))?.whole();
    let timeline = entity.and_then(|entity| Some((entity, world.get::<Timeline>(entity)?)));
    timeline.ok_or_else(|| CommandError::NoComponent("Timeline".into()))
}

/// The timeline that is shown now, and when.
fn now(world: &World) -> Option<(Id, f32, &Timeline)> {
    let (id, seconds) = world.resource::<Shown>().at?;
    let is_edited = world.resource::<Game>().mode() == Mode::Edit;
    let (_, timeline) = timeline(world, id).ok().filter(|_| is_edited)?;
    Some((id, seconds, timeline))
}

/// Where an entity is in the shown moment, counted as its Transform is, and the timeline that has it there.
pub fn place(world: &World, entity: Entity) -> Option<(Id, Transform)> {
    let (id, seconds, timeline) = now(world)?;
    let own = world.get::<SceneId>(entity)?.0;
    let mut place = *world.get::<Transform>(entity)?;
    let mut is_moved = false;
    for track in timeline
        .tracks
        .iter()
        .filter(|track| track.is_of_place(own))
    {
        if let Some(Worth::Numbers(numbers)) = track.at(seconds) {
            is_moved |= track.lay(&mut place, &numbers, origin::zero(world, entity));
        }
    }
    is_moved.then_some((id, place))
}

impl Track {
    fn is_of_place(&self, entity: Id) -> bool {
        self.entity == entity.0 && self.component == TRANSFORM
    }

    /// Whether these are numbers for the field.
    fn lay(&self, place: &mut Transform, numbers: &[f32], zero: Vec3) -> bool {
        let three = || <[f32; 3]>::try_from(numbers).map(Vec3::from).ok();
        let axis = |vector: &mut Vec3, zero: Vec3| {
            let axis = ["x", "y", "z"]
                .iter()
                .position(|axis| self.path.ends_with(axis));
            vector[axis?] = *numbers.first()? - zero[axis?];
            Some(())
        };
        match self
            .path
            .split_once('.')
            .map_or(&*self.path, |(field, _)| field)
        {
            "translation" if self.path.contains('.') => axis(&mut place.translation, zero),
            "scale" if self.path.contains('.') => axis(&mut place.scale, Vec3::ZERO),
            "translation" => three().map(|at| place.translation = at - zero),
            "scale" => three().map(|scale| place.scale = scale),
            "rotation" => {
                let turn = <[f32; 4]>::try_from(numbers).ok();
                turn.map(|turn| place.rotation = Quat::from_array(turn).normalize())
            }
            _ => None,
        }
        .is_some()
    }
}

/// Has what a person moved by hand while a moment is shown be so in that moment, by keys. The scene stays as it is.
pub fn take(world: &mut World, entity: Entity, to: Transform) {
    let Some((_, was)) = place(world, entity) else {
        return;
    };
    let zero = origin::zero(world, entity);
    let Some(own) = world.get::<SceneId>(entity).map(|id| id.0) else {
        return;
    };
    let Some((id, seconds)) = world.resource::<Shown>().at else {
        return;
    };
    let whole = |place: Transform| parts(&place.with_translation(place.translation + zero));
    let (was, to) = (whole(was), whole(to));
    let Ok((holder, _)) = timeline(world, id) else {
        return;
    };
    let mut timeline = world.get_mut::<Timeline>(holder).expect("asked for");
    for (path, (was, to)) in PLACE.into_iter().zip(was.iter().zip(to)) {
        // One axis alone has a track of its own.
        for (axis, number) in ["x", "y", "z"].iter().zip(&to) {
            let path = format!("{path}.{axis}");
            let mut tracks = timeline.tracks.iter_mut();
            if let Some(track) = tracks.find(|track| track.is(own, TRANSFORM, &path)) {
                track.key(seconds, Worth::Numbers(vec![*number]), None);
            }
        }
        let by_axes = |track: &Track| {
            track.is_of_place(own) && track.path.starts_with(path) && track.path != path
        };
        let is_whole = |track: &Track| track.is(own, TRANSFORM, path);
        let has_whole = timeline.tracks.iter().any(is_whole);
        if has_whole || *was != to && !timeline.tracks.iter().any(by_axes) {
            timeline.key(own, TRANSFORM, path, seconds, Worth::Numbers(to), None);
        }
    }
}

impl Track {
    fn key(&mut self, seconds: f32, value: Worth, ease: Option<Ease>) {
        let is_there = |key: &&mut Key| (key.seconds - seconds).abs() < 0.5 / TICK_HZ as f32;
        if let Some(key) = self.keys.iter_mut().find(is_there) {
            key.value = value;
            key.ease = ease.unwrap_or(key.ease);
            return;
        }
        let at = self.keys.partition_point(|key| key.seconds < seconds);
        let ease = ease.unwrap_or_else(|| match at.checked_sub(1) {
            Some(last) => self.keys[last].ease,
            None => Ease::default(),
        });
        self.keys.insert(
            at,
            Key {
                seconds,
                value,
                ease,
            },
        );
    }
}

impl Timeline {
    fn key(
        &mut self,
        entity: Id,
        component: &str,
        path: &str,
        seconds: f32,
        value: Worth,
        ease: Option<Ease>,
    ) {
        let index = (self.tracks.iter()).position(|track| track.is(entity, component, path));
        let index = index.unwrap_or_else(|| {
            self.tracks.push(Track {
                entity: entity.0,
                component: component.into(),
                path: path.into(),
                keys: Vec::new(),
            });
            self.tracks.len() - 1
        });
        self.tracks[index].key(seconds, value, ease);
    }

    fn seconds(&self) -> f32 {
        let keys = self.tracks.iter().filter_map(|track| track.keys.last());
        let ends = keys.map(|key| key.seconds);
        ends.chain(self.marks.last().map(|mark| mark.seconds))
            .fold(0.0, f32::max)
    }
}

/// What a key is for.
pub struct Keyed {
    pub entity: Id,
    /// None: where it is and how it is turned.
    pub field: Option<(String, String)>,
    pub seconds: f32,
    /// None: as it is seen, in the moment that is shown or else in the scene.
    pub value: Option<Value>,
}

/// Makes keys, or changes those that are there at that time.
pub fn key(
    world: &mut World,
    id: Id,
    keyed: Keyed,
    gesture: Option<Gesture>,
) -> Result<(), CommandError> {
    let (holder, now) = timeline(world, id)?;
    let mut now = now.clone();
    let shown = world
        .resource::<Shown>()
        .at
        .filter(|(shown, _)| *shown == id);
    let entity = world.resource::<Ids>().whole(keyed.entity);
    let entity = entity.ok_or(CommandError::NoEntity(keyed.entity))?;
    if keyed.field.is_none() && keyed.value.is_some() {
        return Err(CommandError::BadValue(
            "a `value` needs the `component` and the `path` that it is for".into(),
        ));
    }
    let fields = keyed.field.map_or_else(
        || {
            PLACE[..2]
                .iter()
                .map(|path| (TRANSFORM.to_owned(), (*path).to_owned()))
                .collect()
        },
        |field| vec![field],
    );
    for (component, path) in fields {
        let track = (now.tracks.iter()).find(|track| track.is(keyed.entity, &component, &path));
        let seen = track.zip(shown.filter(|_| keyed.value.is_none()));
        if let Some(worth) = seen.and_then(|(track, (_, seconds))| track.at(seconds)) {
            now.key(keyed.entity, &component, &path, keyed.seconds, worth, None);
            continue;
        }
        let (name, worth) = with_kind(world, &component, |world, kind, registry| {
            let mut all = capture(world, entity, kind, registry)?;
            if let Some(value) = &keyed.value {
                all = kind.set(registry, &all, &path, value)?;
            }
            let field = kind.get(registry, &all, &path)?;
            let worth = worth_of(&field).filter(|worth| fill(&field, worth).is_ok());
            let worth = worth.ok_or_else(|| {
                CommandError::BadValue(format!(
                    "a key is for numbers, a text, or true and false, and this field is {field}"
                ))
            })?;
            Ok((kind.name, worth))
        })?;
        now.key(keyed.entity, name, &path, keyed.seconds, worth, None);
    }
    check_timeline(&mut now).map_err(CommandError::BadValue)?;
    edit::by_hand(world, &[id], gesture, |world| {
        world.entity_mut(holder).insert(now);
    });
    Ok(())
}

fn put_on(world: &mut World) {
    let Some((_, seconds, timeline)) = now(world) else {
        return;
    };
    let tracks = timeline.tracks.clone();
    let mut before = Vec::new();
    for track in tracks {
        let entity = world.resource::<Ids>().whole(Id(track.entity));
        // The hand that moves one has it for now.
        let entity = entity.filter(|_| !gizmo::holds(world, Id(track.entity)));
        let (Some(entity), Some(worth)) = (entity, track.at(seconds)) else {
            continue;
        };
        let place = world.get::<Transform>(entity).copied();
        // One that does not fit is told of when it plays.
        if let Ok(was) = apply(world, entity, &track, &worth) {
            before.push(match place.filter(|_| track.component == TRANSFORM) {
                Some(place) => Covered::Place(entity, place),
                None => Covered::Other(entity, track.component, was),
            });
        }
    }
    world.resource_mut::<Shown>().before = before;
}

fn take_off(world: &mut World) {
    // The last first, as two tracks may be of one component.
    let before = std::mem::take(&mut world.resource_mut::<Shown>().before);
    for covered in before.into_iter().rev() {
        match covered {
            Covered::Place(entity, was) => {
                if let Some(mut place) = world.get_mut::<Transform>(entity) {
                    place.set_if_neq(was);
                }
            }
            Covered::Other(entity, component, was) => {
                if world.get_entity(entity).is_ok() {
                    let _ = with_kind(world, &component, |world, kind, registry| {
                        kind.put(registry, world, entity, &was)
                    });
                }
            }
        }
    }
}

/// One tick of all timelines.
fn play(world: &mut World) {
    let mut found = world.query::<(&SceneId, Entity, &Timeline, Option<&Passed>)>();
    let mut found: Vec<(Id, Entity, Timeline, Option<u32>)> = (found.iter(world))
        .filter(|(_, _, timeline, passed)| timeline.playing || passed.is_some())
        .map(|(id, entity, timeline, passed)| {
            (
                id.0,
                entity,
                timeline.clone(),
                passed.map(|passed| passed.ticks),
            )
        })
        .collect();
    found.sort_by_key(|(id, ..)| *id);
    for (id, holder, timeline, passed) in found {
        let tick_of = |seconds: f32| (f64::from(seconds) * TICK_HZ).round() as u32;
        let end = tick_of(timeline.seconds());
        let next = passed.map_or(0, |passed| passed + 1);
        let tick = match timeline.looped {
            true => next % end.max(1),
            false => next,
        };
        if !timeline.playing || tick > end {
            halt(world, &timeline);
            world.entity_mut(holder).remove::<Passed>();
            if timeline.playing {
                world
                    .get_mut::<Timeline>(holder)
                    .expect("asked for")
                    .playing = false;
                let _ = signal::emit(world, id, "ended", |_| json!(null));
            }
            continue;
        }
        world.entity_mut(holder).insert(Passed { ticks: tick });
        // Where it begins it is put, and does not fly there.
        let jumps = passed.is_none_or(|passed| passed >= tick);
        for track in &timeline.tracks {
            let entity = bones::wake(world, Id(track.entity));
            let worth = track.at((f64::from(tick) / TICK_HZ) as f32);
            // One that is gone, or in a cell that is away, has no part in it.
            let (Some(entity), Some(worth)) = (entity, worth) else {
                continue;
            };
            let is_way = track.component == TRANSFORM && !track.path.starts_with("scale");
            if is_way && is_carrier(world, entity) && !jumps {
                continue;
            }
            match apply(world, entity, track, &worth) {
                Ok(_) if track.component == TRANSFORM => animation::ease(world, entity),
                Ok(_) => {}
                Err(error) if passed.is_none() => {
                    let Track {
                        entity,
                        component,
                        path,
                        ..
                    } = track;
                    let id = id.0;
                    warn!("the timeline {id} can't change {component} {path} of {entity}: {error}");
                }
                Err(_) => {}
            }
        }
        drive(world, &timeline, tick, jumps);
        let is_last = timeline.looped && tick == 0 && passed.is_some();
        for mark in &timeline.marks {
            let at = tick_of(mark.seconds);
            if at == tick || is_last && at == end {
                let _ = signal::emit(world, id, &mark.name, |_| json!(null));
            }
        }
    }
}

/// Whether it goes by its velocity: only so does a body take along who stands on it.
fn is_carrier(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody>(entity) == Some(&RigidBody::Kinematic)
        && world.get::<ChildOf>(entity).is_none()
}

/// The bodies among what a timeline moves.
fn carriers(world: &World, timeline: &Timeline) -> Vec<Entity> {
    let ids = world.resource::<Ids>();
    let of_place = (timeline.tracks.iter()).filter(|track| track.component == TRANSFORM);
    let mut bodies: Vec<Entity> = of_place
        .filter_map(|track| ids.whole(Id(track.entity)))
        .filter(|entity| is_carrier(world, *entity))
        .collect();
    bodies.sort();
    bodies.dedup();
    bodies
}

/// Gives bodies the velocity by which they are at the end of this tick where the timeline has them then.
fn drive(world: &mut World, timeline: &Timeline, tick: u32, jumps: bool) {
    let seconds = (f64::from(tick) / TICK_HZ) as f32;
    for entity in carriers(world, timeline) {
        let now = *world.get::<Transform>(entity).expect("a body has a place");
        let own = world.get::<SceneId>(entity).expect("found by it").0;
        let mut to = now;
        for track in timeline
            .tracks
            .iter()
            .filter(|track| track.is_of_place(own))
        {
            if let Some(Worth::Numbers(numbers)) = track.at(seconds) {
                track.lay(&mut to, &numbers, origin::zero(world, entity));
            }
        }
        let hertz = if jumps { 0.0 } else { TICK_HZ as f32 };
        let turn = to.rotation * now.rotation.inverse();
        let turn = if turn.w < 0.0 { -turn } else { turn };
        world.entity_mut(entity).insert((
            LinearVelocity((to.translation - now.translation) * hertz),
            AngularVelocity(turn.to_scaled_axis() * hertz),
        ));
    }
}

fn halt(world: &mut World, timeline: &Timeline) {
    for entity in carriers(world, timeline) {
        world
            .entity_mut(entity)
            .insert((LinearVelocity::ZERO, AngularVelocity::ZERO));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, ease: Ease, keys: &[(f32, &[f32])]) -> Track {
        let key = |(seconds, numbers): &(f32, &[f32])| Key {
            seconds: *seconds,
            value: Worth::Numbers(numbers.to_vec()),
            ease,
        };
        Track {
            entity: 1,
            component: TRANSFORM.into(),
            path: path.into(),
            keys: keys.iter().map(key).collect(),
        }
    }

    fn numbers_at(track: &Track, seconds: f32) -> Vec<f32> {
        match track.at(seconds) {
            Some(Worth::Numbers(numbers)) => numbers,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn between_two_keys() {
        let keys: &[(f32, &[f32])] = &[(1.0, &[0.0]), (3.0, &[8.0])];
        for (ease, seconds, expected) in [
            (Ease::Linear, 0.0, 0.0),
            (Ease::Linear, 1.5, 2.0),
            (Ease::Linear, 9.0, 8.0),
            (Ease::Hold, 2.9, 0.0),
            (Ease::Hold, 3.0, 8.0),
            (Ease::Smooth, 1.5, 1.25),
            (Ease::Smooth, 2.0, 4.0),
        ] {
            let found = numbers_at(&track("scale.x", ease, keys), seconds);
            assert_eq!(found, [expected], "{ease:?} at {seconds}");
        }
    }

    #[test]
    fn a_smooth_way_goes_through_its_keys_and_no_further() {
        let keys: &[(f32, &[f32])] = &[
            (0.0, &[0.0]),
            (1.0, &[1.0]),
            (1.5, &[4.0]),
            (3.0, &[2.0]),
            (4.0, &[2.0]),
        ];
        let track = track("scale.x", Ease::Smooth, keys);
        let at = |seconds: f32| numbers_at(&track, seconds)[0];
        for (seconds, expected) in keys {
            assert!((at(*seconds) - expected[0]).abs() < 1e-5);
        }
        // Not still where it goes on.
        assert!(at(1.01) - at(1.0) > 0.01);
        for pair in keys.windows(2) {
            let ((from, a), (to, b)) = (pair[0], pair[1]);
            let (low, high) = (a[0].min(b[0]) - 1e-5, a[0].max(b[0]) + 1e-5);
            for step in 0..=20 {
                let now = at(from + (to - from) * step as f32 / 20.0);
                assert!((low..=high).contains(&now), "{now} between {a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn a_rotation_goes_the_short_way() {
        let [a, b] = [0.0, 1.0].map(|turn| Quat::from_rotation_y(turn).to_array());
        let b = b.map(|number| -number);
        for ease in [Ease::Linear, Ease::Smooth] {
            let track = track("rotation", ease, &[(0.0, &a), (1.0, &b)]);
            let half = Quat::from_slice(&numbers_at(&track, 0.5));
            assert!(half.is_normalized());
            assert!(
                half.angle_between(Quat::from_rotation_y(0.5)) < 1e-3,
                "{ease:?}"
            );
        }
    }

    #[test]
    fn what_a_field_takes() {
        for (now, worth, expected) in [
            (
                json!([0.0, 1.0]),
                Worth::Numbers(vec![2.0, 3.0]),
                Some(json!([2.0, 3.0])),
            ),
            (
                json!({"A": {"b": 3}}),
                Worth::Numbers(vec![4.6]),
                Some(json!({"A": {"b": 5}})),
            ),
            (json!("Walk"), Worth::Text("Run".into()), Some(json!("Run"))),
            (json!(true), Worth::Is(false), Some(json!(false))),
            (json!([0.0, 1.0]), Worth::Numbers(vec![2.0]), None),
            (json!("Walk"), Worth::Numbers(vec![]), None),
            (json!(1.0), Worth::Is(true), None),
        ] {
            assert_eq!(fill(&now, &worth).ok(), expected, "{now} {worth:?}");
        }
    }
}
