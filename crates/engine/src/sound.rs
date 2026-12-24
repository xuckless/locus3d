//! Sounds: files of the project, played by the `Sound` of an entity or once by `play_sound`. What plays, how far it is and
//! how loud it is at the listener's ear goes by the ticks, with or without anyone who hears it, so a playtest repeats and
//! agents can read it. The mixer (`mix`) only follows; it is there when a person is, or when it is to be recorded.

#[cfg_attr(not(target_os = "linux"), path = "sound/no_device.rs")]
mod device;
mod file;
mod mix;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use avian3d::prelude::{ColliderOf, PhysicsSystems, RigidBody, SpatialQuery, SpatialQueryFilter};
use bevy::ecs::system::SystemState;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures::check_ready};
use locus_protocol::{Bus as Mixed, CommandError, Components, Id, Level, Mode, Sounds as Listed};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::author::{self, close};
use crate::bones;
use crate::ids::{Ids, SceneId, owner};
use crate::mode::{self, Game};
use crate::model::ASSETS;
use crate::origin::Origin;
use crate::script::{Project, inside};
use crate::senses::{self, Presence};
use crate::terrain::scatter::Chance;
use crate::{Screen, TICK_HZ, cameras, interface, server, signal, strike};
use file::{ENDINGS, Head, Samples};
use mix::{Heard, Mixer};

/// The signal of an entity whose sound is over.
const ENDED: &str = "ended";
/// Set to anything, no engine plays aloud.
const SILENT: &str = "LOCUS_SILENT";

/// Plays a sound file of the project where the entity is. For one that is over soon, such as a hit, there is `play_sound`.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub struct Sound {
    /// Its path in `assets/`, such as "sounds/fire.ogg": WAV, OGG (Vorbis) or FLAC.
    pub file: String,
    /// On again after it was off, it plays from the beginning.
    pub on: bool,
    /// Over and over. Else the entity emits "ended" when it is over.
    pub looped: bool,
    /// Plays only when the entity emits this signal, such as "touched", and from the beginning each time. Empty: at once.
    /// "struck" plays it where the body or the bone struck, the harder the louder: from 5 metres a second on with all of
    /// `volume`.
    pub when: String,
    /// From 0 for silence to 1 for as loud as the file is.
    pub volume: f32,
    /// 2 is an octave higher and twice as fast.
    pub pitch: f32,
    /// By which part the pitch is higher or lower by chance, another one each time, from 0 to 1. Steps want 0.1.
    pub chance: f32,
    /// How far it is heard, in metres; it is as loud as `volume` within a fifteenth of that. With 0 it is everywhere alike, as
    /// music is.
    pub reach: f32,
    /// Quieter and dull when a wall is between.
    pub muffles: bool,
    pub bus: Bus,
}

/// What a player can make louder and quieter by itself.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Bus {
    #[default]
    Effects,
    Music,
    Voices,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            file: String::new(),
            on: true,
            looped: false,
            when: String::new(),
            volume: 1.0,
            pitch: 1.0,
            chance: 0.0,
            reach: 40.0,
            muffles: true,
            bus: Bus::Effects,
        }
    }
}

pub fn check_component(sound: &mut Sound) -> Result<(), String> {
    let path = Path::new(&sound.file);
    let ends = |end: &str| path.extension().is_some_and(|own| own == end);
    let rows = [
        (
            // None yet: someone is about to choose it.
            sound.file.is_empty() || (inside(path) && ENDINGS.iter().any(|end| ends(end))),
            "a sound is a file's path inside the project's assets directory, WAV, OGG or FLAC, such as \"sounds/fire.ogg\"",
        ),
        ((0.0..=1.0).contains(&sound.volume), "volume is from 0 to 1"),
        (
            (0.05..=20.0).contains(&sound.pitch),
            "pitch is from 0.05 to 20; 1 is as the file is",
        ),
        ((0.0..=1.0).contains(&sound.chance), "chance is from 0 to 1"),
        (
            sound.reach >= 0.0,
            "reach is in metres, or 0 for everywhere",
        ),
    ];
    match rows.into_iter().find(|(fits, _)| !fits) {
        Some((_, right)) => Err(right.into()),
        None => Ok(()),
    }
}

/// Refuses files that are not there or can't be read.
pub fn check(_: &TypeRegistry, project: &Path, components: &Components) -> Result<(), String> {
    let sound = components.get("Sound");
    let file = sound.and_then(|sound| sound["file"].as_str());
    match file.filter(|file| !file.is_empty()) {
        Some(file) => head(project, file).map(drop),
        None => Ok(()),
    }
}

fn head(project: &Path, file: &str) -> Result<Head, String> {
    let path = project.join(ASSETS).join(file);
    if path.is_file() {
        return file::head(&path).map_err(|error| format!("{file}: {error}"));
    }
    let all = all(project);
    Err(match &close(file, all.iter().map(String::as_str))[..] {
        [] => format!("there is no file {file}; the project's sounds are {all:?}"),
        close => format!("there is no file {file}; close to it are {close:?}"),
    })
}

/// Those that the project has.
fn all(project: &Path) -> Vec<String> {
    let assets = project.join(ASSETS);
    let found = locus_cook::files(&assets, &ENDINGS).unwrap_or_default();
    let named = (found.iter()).filter_map(|path| path.strip_prefix(&assets).ok()?.to_str());
    named.map(str::to_owned).collect()
}

/// A sound of an entity, or one of none.
struct Playing {
    owner: Option<Entity>,
    /// Who made it, if that is not its owner.
    by: Option<Entity>,
    sound: Sound,
    state: State,
    /// Another one each time it begins.
    key: u64,
    at: Vec3,
    /// By how much the chance makes it higher.
    tuned: f32,
    /// How long it is, in its own seconds.
    length: f64,
    clock: f64,
    /// Whether a wall is between, and how much that is heard yet: it takes a moment to change.
    behind: bool,
    muffled: f32,
    /// At the listener's ear.
    loudness: f32,
    /// As the listener has it.
    from: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// For its signal, or it is over, or off.
    Silent,
    Plays,
}

/// A file that was played in this game.
struct Known {
    head: Result<Head, String>,
    samples: Loading,
}

enum Loading {
    /// Nobody hears it.
    Not,
    Reading(Task<Result<Samples, String>>),
    There(Arc<Samples>),
    Failed,
}

/// What others can hear of one with a `Presence`.
#[derive(Clone, Serialize, Deserialize)]
pub struct Noise {
    key: u64,
    tick: u64,
    pub maker: Id,
    /// In the world.
    pub at: DVec3,
    /// How far it is heard by what it is and how loud, in metres.
    pub reach: f32,
    pub muffles: bool,
}

#[derive(Resource, Default)]
pub struct Sounds {
    playing: Vec<Playing>,
    /// Those of the last `senses::EVERY` ticks, as each one listens only so often.
    noises: Vec<Noise>,
    known: BTreeMap<String, Known>,
    /// How many began in this game.
    begun: u64,
    volumes: BTreeMap<Mixed, f32>,
    /// The tick of the last frame.
    tick: u64,
}

/// Where it goes, if anywhere. On the main thread, as Firewheel wants it.
#[derive(Default)]
enum Out {
    #[default]
    Nowhere,
    /// There is no device, or it is not to be used.
    Never,
    To(Box<Mixer>),
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Sounds>()
        .insert_non_send(Out::default())
        .add_systems(
            FixedPostUpdate,
            tick.after(PhysicsSystems::Last)
                .after(strike::strike)
                .before(senses::notice),
        )
        .add_systems(Last, hear);
}

impl Playing {
    fn new(owner: Option<Entity>, sound: Sound) -> Self {
        Self {
            owner,
            by: None,
            sound,
            state: State::Silent,
            key: 0,
            at: Vec3::ZERO,
            tuned: 1.0,
            length: 0.0,
            clock: 0.0,
            behind: false,
            muffled: 0.0,
            loudness: 0.0,
            from: Vec3::NEG_Z,
        }
    }

    fn pitch(&self) -> f32 {
        self.sound.pitch * self.tuned
    }
}

impl Sounds {
    fn know(&mut self, project: &Path, file: &str) -> &Known {
        (self.known.entry(file.to_owned())).or_insert_with(|| Known {
            head: head(project, file),
            samples: Loading::Not,
        })
    }

    /// Plays one from the beginning. One whose file is broken stays silent, and is told of once.
    fn begin(&mut self, world: &mut World, one: &mut Playing) {
        let project = world.resource::<Project>().0.clone();
        let is_new = !self.known.contains_key(&one.sound.file);
        let length = match &self.know(&project, &one.sound.file).head {
            Ok(head) => f64::from(head.seconds()),
            Err(error) if is_new => {
                let error = error.clone();
                return server::say(world, Level::Error, &one.sound.file, error);
            }
            Err(_) => return,
        };
        self.begun += 1;
        let chance = 2.0 * Chance(self.begun).roll() - 1.0;
        one.state = State::Plays;
        one.key = self.begun;
        one.tuned = 1.0 + 0.95 * one.sound.chance * chance;
        one.length = length;
        one.clock = 0.0;
        // What begins behind a wall is so from its beginning.
        one.muffled = f32::NAN;
    }

    pub fn noises(&self) -> &[Noise] {
        &self.noises
    }

    pub fn is_heard(&self) -> bool {
        self.playing.iter().any(|one| one.state == State::Plays)
    }
}

/// Goes on by a tick.
fn tick(world: &mut World) {
    let ended: Vec<Entity> = world.resource_scope(|world, mut sounds: Mut<Sounds>| {
        let mut playing = std::mem::take(&mut sounds.playing);
        follow_entities(world, &mut sounds, &mut playing);
        let ear = ear(world);
        let mut ended = Vec::new();
        let tick = world.resource::<Game>().tick();
        let noises = &mut sounds.noises;
        noises.retain(|noise| noise.tick + senses::EVERY > tick);
        for one in playing.iter_mut().filter(|one| one.state == State::Plays) {
            listen(world, ear, one);
            if let Some(noise) = noise(world, one, tick) {
                noises.retain(|other| other.key != noise.key);
                noises.push(noise);
            }
            one.clock += f64::from(one.pitch()) / TICK_HZ;
            if one.sound.looped {
                one.clock %= one.length;
            } else if one.clock >= one.length {
                one.state = State::Silent;
                ended.extend(one.owner);
            }
        }
        playing.retain(|one| one.owner.is_some() || one.state == State::Plays);
        sounds.playing = playing;
        ended
    });
    for entity in ended {
        if let Some(SceneId(id)) = world.get(entity).copied() {
            // It was there a moment ago.
            let _ = signal::emit(world, id, ENDED, |_| Value::Null);
        }
    }
}

/// Brings those of entities to what their components say.
fn follow_entities(world: &mut World, sounds: &mut Sounds, playing: &mut Vec<Playing>) {
    let mut found = world.query::<(Entity, &Sound)>();
    let mut wanted: BTreeMap<Entity, Sound> = (found.iter(world))
        .filter(|(_, sound)| !sound.file.is_empty())
        .map(|(entity, sound)| (entity, sound.clone()))
        .collect();
    playing.retain_mut(|one| {
        let Some(owner) = one.owner else {
            return true;
        };
        let is_same = |sound: &mut Sound| sound.file == one.sound.file;
        wanted.get_mut(&owner).is_some_and(is_same)
    });
    for one in &mut *playing {
        let Some(sound) = one.owner.and_then(|owner| wanted.remove(&owner)) else {
            continue;
        };
        let is_turned_on = sound.on && !one.sound.on && sound.when.is_empty();
        one.sound = sound;
        if !one.sound.on {
            one.state = State::Silent;
        } else if is_turned_on {
            sounds.begin(world, one);
        }
    }
    let mut new: Vec<(Entity, Sound)> = wanted.into_iter().collect();
    // By their ids, as what each begins with goes by how many began before it.
    new.sort_by_key(|(entity, _)| world.get::<SceneId>(*entity).map(|id| id.0));
    for (entity, sound) in new {
        let begins = sound.on && sound.when.is_empty();
        let mut one = Playing::new(Some(entity), sound);
        if begins {
            sounds.begin(world, &mut one);
        }
        playing.push(one);
    }
}

/// Where the listener is: the camera that the game is seen by.
fn ear(world: &mut World) -> Option<GlobalTransform> {
    let camera = cameras::eye_in_use(world).or_else(|| cameras::scene_camera(world))?;
    Some(cameras::place(world, camera))
}

/// What is left of the loudness behind a wall.
pub const THROUGH: f32 = 0.45;

/// How one is heard from there.
fn listen(world: &mut World, ear: Option<GlobalTransform>, one: &mut Playing) {
    /// Walls are looked for every so many ticks.
    const LOOKS: u64 = 6;
    /// How long it takes to be heard that one came between, in seconds.
    const EASES: f32 = 0.2;
    if let Some(owner) = one.owner {
        one.at = cameras::place(world, owner).translation();
    }
    if one.sound.reach == 0.0 {
        (one.muffled, one.loudness) = (0.0, one.sound.volume);
        return;
    }
    let Some(ear) = ear else {
        one.loudness = 0.0;
        return;
    };
    let far = ear.translation().distance(one.at);
    one.from = ear.affine().inverse().transform_point3(one.at);
    let fade = 1.0 - (far / one.sound.reach).min(1.0).powi(4);
    let near = one.sound.reach / 15.0;
    let loudness = one.sound.volume * (near / far.max(near)) * fade * fade;
    let tick = world.resource::<Game>().tick();
    let is_new = one.muffled.is_nan();
    if is_new || (tick + one.key).is_multiple_of(LOOKS) {
        one.behind =
            one.sound.muffles && loudness > 0.0 && is_behind(world, ear.translation(), one);
    }
    let behind = f32::from(one.behind);
    one.muffled = match is_new {
        true => behind,
        false => {
            let step = 1.0 / (EASES * TICK_HZ as f32);
            one.muffled + (behind - one.muffled).clamp(-step, step)
        }
    };
    one.loudness = loudness * (1.0 + (THROUGH - 1.0) * one.muffled);
}

/// What others can hear of it now. Whose it is: that of the nearest one with a `Presence`, from who made it upwards.
fn noise(world: &World, one: &Playing, tick: u64) -> Option<Noise> {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let maker = std::iter::successors(one.owner.or(one.by), above)
        .find(|entity| world.get::<Presence>(*entity).is_some())?;
    let reach = one.sound.reach * one.sound.volume;
    (reach > 0.0).then_some(Noise {
        key: one.key,
        tick,
        maker: world.get::<SceneId>(maker)?.0,
        at: one.at.as_dvec3() + world.resource::<Origin>().0.as_dvec3(),
        reach,
        muffles: one.sound.muffles,
    })
}

fn is_behind(world: &mut World, ear: Vec3, one: &Playing) -> bool {
    let mut state = SystemState::<SpatialQuery>::new(world);
    let world = &*world;
    let bodies = state.get(world).expect("the engine has physics");
    let own = one.owner.and_then(|entity| owner(world, entity));
    is_wall_between(
        world,
        &bodies,
        &SpatialQueryFilter::default(),
        [ear, one.at],
        own,
    )
}

/// Whether something that stands still is between an ear and what one of `own` makes heard. What moves, such as the character
/// before its camera, is no wall.
pub fn is_wall_between(
    world: &World,
    bodies: &SpatialQuery,
    all: &SpatialQueryFilter,
    [ear, at]: [Vec3; 2],
    own: Option<Id>,
) -> bool {
    /// It may lie on the floor, or hang on a wall.
    const BESIDE: f32 = 0.2;
    let way = at - ear;
    let Ok(towards) = Dir3::new(way) else {
        return false;
    };
    let is_wall = |entity| {
        let body = world.get::<ColliderOf>(entity);
        let body = body.and_then(|of| world.get::<RigidBody>(of.body));
        body.is_some_and(RigidBody::is_static) && (own.is_none() || owner(world, entity) != own)
    };
    let reach = way.length() - BESIDE;
    (reach > 0.0) && (bodies.cast_ray_predicate(ear, towards, reach, true, all, &is_wall)).is_some()
}

/// Once a frame: lets those hear it who can.
fn hear(world: &mut World) {
    let Some(mut out) = world.remove_non_send::<Out>() else {
        return;
    };
    let ticks = {
        let now = world.resource::<Game>().tick();
        let mut sounds = world.resource_mut::<Sounds>();
        let last = std::mem::replace(&mut sounds.tick, now);
        now.saturating_sub(last)
    };
    if matches!(out, Out::Nowhere) && world.resource::<Sounds>().is_heard() {
        out = open(world);
    }
    let done = match &mut out {
        Out::To(mixer) => mix(world, mixer, ticks),
        Out::Nowhere | Out::Never => Ok(()),
    };
    if let Err(error) = done {
        server::say(
            world,
            Level::Error,
            "sound",
            format!("{error}. It is silent from now on"),
        );
        out = Out::Never;
    }
    world.insert_non_send(out);
}

/// When the first sound comes.
fn open(world: &mut World) -> Out {
    let is_for_people = match world.resource::<Screen>() {
        Screen::Window | Screen::Editor => std::env::var_os(SILENT).is_none(),
        // Tests and agents play here, and whoever sits at the machine is to have peace.
        Screen::Headless | Screen::NoGpu => false,
    };
    if !is_for_people {
        return Out::Nowhere;
    }
    match Mixer::aloud() {
        Ok(mixer) => Out::To(Box::new(mixer)),
        Err(error) => {
            let text = format!("there is no sound: {error}. The game goes on without");
            server::say(world, Level::Warn, "sound", text);
            Out::Never
        }
    }
}

fn mix(world: &mut World, mixer: &mut Mixer, ticks: u64) -> Result<(), String> {
    load(world, mixer.is_file());
    let runs = match mixer.is_file() {
        true => ticks > 0,
        false => mode::ticking(world) && !interface::stops(world),
    };
    let sounds = world.resource::<Sounds>();
    let heard: Vec<Heard> = (sounds.playing.iter())
        .filter(|one| one.state == State::Plays)
        .filter_map(|one| {
            let Loading::There(samples) = &sounds.known.get(&one.sound.file)?.samples else {
                return None;
            };
            Some(Heard {
                key: one.key,
                samples: samples.clone(),
                clock: one.clock,
                looped: one.sound.looped,
                pitch: one.pitch(),
                loudness: one.loudness,
                from: (one.sound.reach > 0.0).then_some(one.from),
                muffled: one.muffled,
                bus: match one.sound.bus {
                    Bus::Effects => Mixed::Effects,
                    Bus::Music => Mixed::Music,
                    Bus::Voices => Mixed::Voices,
                },
            })
        })
        .collect();
    let volume = |bus| sounds.volumes.get(&bus).copied().unwrap_or(1.0);
    if mixer.is_file() && !runs {
        return Ok(());
    }
    mixer.follow(&heard, volume, runs)?;
    mixer.write(ticks as f64 / TICK_HZ)
}

/// Has the files read that play, beside the game or, for a recording, at once.
fn load(world: &mut World, waits: bool) {
    let project = world.resource::<Project>().0.clone();
    let mut wrong = Vec::new();
    let mut sounds = world.resource_mut::<Sounds>();
    for (file, known) in &mut sounds.known {
        if matches!(known.samples, Loading::Not) && known.head.is_ok() {
            let path = project.join(ASSETS).join(file);
            let read = async move { file::samples(&path) };
            known.samples = Loading::Reading(AsyncComputeTaskPool::get().spawn(read));
        }
        let Loading::Reading(task) = &mut known.samples else {
            continue;
        };
        let read = match waits {
            true => Some(block_on(task)),
            false => check_ready(task),
        };
        known.samples = match read {
            Some(Ok(samples)) => Loading::There(Arc::new(samples)),
            Some(Err(error)) => {
                wrong.push((file.clone(), error));
                Loading::Failed
            }
            None => continue,
        };
    }
    for (file, error) in wrong {
        server::say(world, Level::Error, &file, error);
    }
}

/// Plays a file once: at a place, or without one everywhere alike. `with` are fields of a `Sound`, and in `by` the id of who
/// makes it.
pub fn play(
    world: &mut World,
    file: String,
    at: Option<Vec3>,
    with: &Value,
) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    if mode == Mode::Edit {
        return Err(CommandError::WrongMode(mode));
    }
    let mut with = with.clone();
    let by = with.as_object_mut().and_then(|with| with.remove("by"));
    let by = by.map(serde_json::from_value::<Id>).transpose();
    let by = by.map_err(|error| CommandError::BadValue(format!("by: {error}")))?;
    let find = |id: Id| bones::wake(world, id).ok_or(CommandError::NoEntity(id));
    let by = by.map(find).transpose()?;
    let registry = world.resource::<AppTypeRegistry>().clone();
    let given = match with {
        Value::Null => "{}".into(),
        some => some.to_string(),
    };
    let sound: Result<Sound, String> =
        author::from_text(&registry.read(), &given).map_err(|error| error.to_string());
    let mut sound = sound.map_err(CommandError::BadValue)?;
    sound.file = file;
    if at.is_none() {
        sound.reach = 0.0;
    }
    check_component(&mut sound).map_err(CommandError::BadValue)?;
    let project = world.resource::<Project>().0.clone();
    world.resource_scope(|world, mut sounds: Mut<Sounds>| {
        (sounds.know(&project, &sound.file).head.clone()).map_err(CommandError::BadValue)?;
        let mut one = Playing::new(None, sound);
        (one.at, one.by) = (at.unwrap_or_default(), by);
        sounds.begin(world, &mut one);
        sounds.playing.push(one);
        Ok(())
    })
}

/// Whether the sound of an entity waits for this signal.
pub fn waits(world: &World, entity: Entity, signal: &str) -> bool {
    let sound = world.get::<Sound>(entity);
    sound.is_some_and(|sound| sound.on && sound.when == signal)
}

/// Plays it: from where the entity is, or where its data say that it happened, beside those that play already.
pub fn hears(world: &mut World, entity: Entity, signal: &str, data: &Value) {
    /// A strike of so many metres a second is as loud as the sound's volume.
    const HARD: f64 = 5.0;
    if !waits(world, entity, signal) {
        return;
    }
    let place = signal::place(world, data);
    let speed = data.get("speed").and_then(Value::as_f64);
    world.resource_scope(|world, mut sounds: Mut<Sounds>| {
        let mut playing = std::mem::take(&mut sounds.playing);
        if let Some(at) = place {
            let mut sound = world.get::<Sound>(entity).expect("it waits").clone();
            sound.volume *= speed.map_or(1.0, |speed| (speed / HARD).min(1.0)) as f32;
            sound.looped = false;
            let mut one = Playing::new(None, sound);
            (one.at, one.by) = (at, Some(entity));
            sounds.begin(world, &mut one);
            playing.push(one);
        } else if let Some(one) = playing.iter_mut().find(|one| one.owner == Some(entity)) {
            sounds.begin(world, one);
        }
        sounds.playing = playing;
    });
}

/// How loud a bus is, from 0 to 1, until the game ends.
pub fn set_volume(world: &mut World, bus: Mixed, volume: f32) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    if mode == Mode::Edit {
        return Err(CommandError::WrongMode(mode));
    }
    if !(0.0..=1.0).contains(&volume) {
        return Err(CommandError::BadValue("a volume is from 0 to 1".into()));
    }
    world.resource_mut::<Sounds>().volumes.insert(bus, volume);
    Ok(())
}

/// The engine's zero has moved: all that is in its space goes along.
pub fn move_by(world: &mut World, by: Vec3) {
    for one in &mut world.resource_mut::<Sounds>().playing {
        one.at += by;
    }
}

/// For a game that has ended.
pub fn end(world: &mut World) {
    *world.resource_mut::<Sounds>() = Sounds::default();
}

/// What is heard in a game that is saved.
#[derive(Serialize, Deserialize)]
pub struct Kept {
    begun: u64,
    volumes: BTreeMap<Mixed, f32>,
    sounds: Vec<KeptSound>,
    /// Else one that listens only after the load would miss what was just heard.
    #[serde(default)]
    noises: Vec<Noise>,
}

/// As a `Playing`.
#[derive(Serialize, Deserialize)]
struct KeptSound {
    /// Whose it is, if anybody's.
    id: Option<Id>,
    #[serde(default)]
    by: Option<Id>,
    sound: Value,
    /// Else it is over, or waits for its signal.
    plays: bool,
    key: u64,
    /// In the world.
    at: Vec3,
    tuned: f32,
    length: f64,
    clock: f64,
    behind: bool,
    /// None before its first tick.
    muffled: Option<f32>,
    loudness: f32,
    from: Vec3,
}

pub fn keep(world: &World) -> Kept {
    let sounds = world.resource::<Sounds>();
    let registry = world.resource::<AppTypeRegistry>().read();
    let origin = world.resource::<Origin>().0;
    let id = |entity| world.get::<SceneId>(entity).map(|id| id.0);
    let keep = |one: &Playing| KeptSound {
        id: one.owner.and_then(id),
        by: one.by.and_then(id),
        sound: author::to_json(&registry, &one.sound),
        plays: one.state == State::Plays,
        key: one.key,
        at: one.at + origin,
        tuned: one.tuned,
        length: one.length,
        clock: one.clock,
        behind: one.behind,
        muffled: Some(one.muffled).filter(|muffled| !muffled.is_nan()),
        loudness: one.loudness,
        from: one.from,
    };
    // One of an entity that is gone is forgotten in the next tick.
    let is_somebodys =
        |one: &&Playing| (one.owner).is_none_or(|owner| world.get::<SceneId>(owner).is_some());
    Kept {
        begun: sounds.begun,
        volumes: sounds.volumes.clone(),
        sounds: (sounds.playing.iter().filter(is_somebodys))
            .map(keep)
            .collect(),
        noises: sounds.noises.clone(),
    }
}

/// For a game that was loaded: all goes on from where it was.
pub fn go_on(world: &mut World, kept: Kept) {
    if let Some(mut out) = world.get_non_send_mut::<Out>()
        && let Out::To(mixer) = &mut *out
    {
        mixer.silence();
    }
    for id in (kept.sounds.iter()).flat_map(|one| [one.id, one.by].into_iter().flatten()) {
        bones::wake(world, id);
    }
    let origin = world.resource::<Origin>().0;
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let ids = world.resource::<Ids>();
    let playing = kept.sounds.into_iter().filter_map(|one| {
        let owner = one.id.map(|id| ids.whole(id));
        if owner == Some(None) {
            return None;
        }
        // One that an older engine kept in another way begins anew.
        let sound = author::from_text(&registry, &one.sound.to_string()).ok()?;
        Some(Playing {
            state: match one.plays {
                true => State::Plays,
                false => State::Silent,
            },
            key: one.key,
            at: one.at - origin,
            tuned: one.tuned,
            length: one.length,
            clock: one.clock,
            behind: one.behind,
            muffled: one.muffled.unwrap_or(f32::NAN),
            loudness: one.loudness,
            from: one.from,
            owner: owner.flatten(),
            by: one.by.and_then(|by| ids.whole(by)),
            sound,
        })
    });
    let playing = playing.collect();
    let tick = world.resource::<Game>().tick();
    let project = world.resource::<Project>().0.clone();
    let mut sounds = world.resource_mut::<Sounds>();
    *sounds = Sounds {
        playing,
        noises: kept.noises,
        begun: kept.begun,
        volumes: kept.volumes,
        tick,
        known: std::mem::take(&mut sounds.known),
    };
    let files: Vec<String> = (sounds.playing.iter())
        .map(|one| one.sound.file.clone())
        .collect();
    for file in files {
        sounds.know(&project, &file);
    }
}

/// Writes what is to be heard into a file, tick by tick, or without one ends that.
pub fn record(world: &mut World, path: Option<&Path>) -> Result<(), CommandError> {
    let is_silent = matches!(world.resource(), Screen::Headless | Screen::NoGpu);
    if !is_silent {
        let text = "sound is recorded only by an engine without a window, which plays none";
        return Err(CommandError::BadValue(text.into()));
    }
    let before = world.remove_non_send::<Out>();
    let finished = match before {
        Some(Out::To(mixer)) => mixer.finish(),
        _ => Ok(()),
    };
    let next = match path {
        Some(path) => Mixer::into_file(path).map(|mixer| Out::To(Box::new(mixer))),
        None => Ok(Out::Nowhere),
    };
    let (out, begun) = match next {
        Ok(out) => (out, Ok(())),
        Err(error) => (Out::Nowhere, Err(error)),
    };
    world.insert_non_send(out);
    finished.and(begun).map_err(CommandError::File)
}

/// Whether it is recorded. Then each tick is to be a frame.
pub fn is_recorded(world: &World) -> bool {
    matches!(world.get_non_send(), Some(Out::To(mixer)) if mixer.is_file())
}

/// The answer to the `Sounds` command.
pub fn list(world: &mut World) -> Listed {
    let project = world.resource::<Project>().0.clone();
    let mut users: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for file in all(&project) {
        users.insert(file, Vec::new());
    }
    let mut found = world.query::<(&SceneId, &Sound)>();
    for (id, sound) in (found.iter(world)).filter(|(_, sound)| !sound.file.is_empty()) {
        users.entry(sound.file.clone()).or_default().push(id.0);
    }
    let files = users.into_iter().map(|(file, mut entities)| {
        entities.sort_unstable();
        let head = head(&project, &file);
        locus_protocol::SoundFile {
            seconds: head.as_ref().map(Head::seconds).ok(),
            error: head.err(),
            file,
            entities,
        }
    });
    let origin = world.resource::<Origin>().0;
    let sounds = world.resource::<Sounds>();
    let playing = sounds
        .playing
        .iter()
        .filter(|one| one.state == State::Plays);
    let playing = playing.map(|one| locus_protocol::PlayingSound {
        id: (one.owner).and_then(|owner| Some(world.get::<SceneId>(owner)?.0)),
        file: one.sound.file.clone(),
        at: (one.sound.reach > 0.0).then_some((one.at + origin).into()),
        seconds: one.clock as f32,
        looped: one.sound.looped,
        pitch: one.pitch(),
        loudness: one.loudness,
        behind_wall: one.behind,
    });
    Listed {
        files: files.collect(),
        playing: playing.collect(),
        volumes: sounds.volumes.clone(),
    }
}
