//! Effects: sparks, dust, smoke, fire and trails, each a file of the project, played by the `Effect` of an entity or once by
//! `burst`. The particles are the GPU's alone: nothing in a game can depend on them, and without a GPU all else here
//! goes the same way.
//!
//! An effect goes on by the game's ticks. While they are stepped, each tick is a frame of its own (`execute`), so that the
//! same seed and the same ticks give the same particles.

pub mod ground;
mod light;
mod look;

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use avian3d::prelude::{SpatialQuery, SpatialQueryFilter};
use bevy::camera::RenderTarget;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::render::RenderApp;
use bevy::render::camera::CameraRenderGraph;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy_hanabi::{
    CompiledParticleEffect, EffectAsset, EffectMaterial, EffectProperties, EffectSimulation,
    EffectSimulationTime, EffectSpawner, EffectSystems, HanabiPlugin, ParticleEffect,
};
use locus_protocol::{CommandError, Components, Effects as Listed, Id, Level, Mode, ScriptError};

use crate::author::{self, close};
use crate::cameras::Shutter;
use crate::environment;
use crate::graph::{misread, told};
use crate::ids::SceneId;
use crate::instance::{Stamp, stamp};
use crate::mode::{self, Game};
use crate::model::ASSETS;
use crate::origin::Origin;
use crate::schema::schema;
use crate::script::{Project, inside};
use crate::{Screen, TICK_HZ, cameras, interface, picture, server, signal};
use ground::{Square, Squares};
use light::Rooms;
use look::Ask;

/// What the files are called, so that they are told from other JSON.
pub const ENDING: &str = ".effect.json";

/// Plays an effect file of the project where the entity is, for as long as it is on: along the entity's own Y, wherever it
/// goes. For one that is over soon, such as a hit, there is `burst`.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Effect {
    /// Its path in `assets/`, such as "effects/fire.effect.json".
    pub file: String,
    /// Off, nothing new comes, and what is there lives to its end. On again it starts anew, with its `burst`.
    pub on: bool,
    /// Plays once each time that the entity emits this signal, such as "touched". "struck" plays it where the body or the
    /// bone struck, away from what it struck. Empty: all the time.
    pub when: String,
    /// Another one gives other chances.
    pub seed: u32,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            file: String::new(),
            on: true,
            when: String::new(),
            seed: 0,
        }
    }
}

/// What an effect file holds.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct EffectFile {
    /// All play at once: a fire has flames, smoke and sparks.
    pub parts: Vec<EffectPart>,
    /// How long the command and the function `burst` have those come that come at a `rate`.
    pub seconds: f32,
}

impl Default for EffectFile {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            seconds: 0.5,
        }
    }
}

/// One kind of particle. Sizes are in metres, times in seconds; two numbers are the least and the most, by chance between.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct EffectPart {
    pub look: EffectLook,
    pub blend: EffectBlend,
    /// How many come at once in the beginning.
    pub burst: u32,
    /// How many come in a second.
    pub rate: f32,
    pub life: Vec2,
    pub from: EffectFrom,
    /// In metres a second.
    pub speed: Vec2,
    /// How far from the effect's Y they fly, in degrees: 0 along it, 90 half around, 180 to all sides.
    pub spread: f32,
    /// How much they fall: 1 as stones do; smoke rises with less than 0.
    pub gravity: f32,
    /// How much of its speed the air takes: with 1 about two thirds in a second.
    pub drag: f32,
    /// How much the air moves them about, in metres a second for each second.
    pub swirl: f32,
    /// How wide, by one or more numbers evenly over the life. The edge of a `Trail` is so long, along the effect's Y.
    pub size: Vec<f32>,
    /// By which part of its size one can be smaller or larger, from 0 to 1.
    pub vary: f32,
    /// Red, green, blue and alpha from 0 to 1, by one or more colours evenly over the life.
    pub color: Vec<Vec4>,
    /// Times the colour: above 1 it shines, and blooms.
    pub glow: f32,
    /// How much it is lit by the lights and the sky, from 0 for what shines itself to 1 for smoke and dust.
    pub lit: f32,
    /// What stands still stops them, and they keep this part of their speed: 0 lies down or creeps along, 0.5 jumps. With
    /// null they fall through.
    pub bounce: Option<f32>,
    /// They go along with the effect when it moves, as the flame of a torch.
    pub follows: bool,
}

impl Default for EffectPart {
    fn default() -> Self {
        Self {
            look: EffectLook::Soft,
            blend: EffectBlend::Over,
            burst: 0,
            rate: 0.0,
            life: Vec2::ONE,
            from: EffectFrom::Point,
            speed: Vec2::ONE,
            spread: 30.0,
            gravity: 0.0,
            drag: 0.0,
            swirl: 0.0,
            size: vec![0.1],
            vary: 0.3,
            color: vec![Vec4::ONE],
            glow: 1.0,
            lit: 0.0,
            bounce: None,
            follows: false,
        }
    }
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum EffectLook {
    /// A round spot without an edge.
    #[default]
    Soft,
    /// A cloud, each another one.
    Smoke,
    /// A streak along its way, the longer the faster it is.
    Spark,
    /// A band that the effect's own Y leaves where it goes, as behind a sword. Of the numbers `life`, `size`, `color`,
    /// `glow` and `blend` count.
    Trail,
    Picture {
        /// A PNG or JPEG file in `assets/`.
        file: String,
        /// How many pictures it has beside and below each other. They are shown one after the other over the life.
        #[reflect(default = "one_picture")]
        frames: UVec2,
        /// Each is turned another way.
        #[reflect(default)]
        turned: bool,
    },
}

fn one_picture() -> UVec2 {
    UVec2::ONE
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum EffectBlend {
    /// Covers what is behind it.
    #[default]
    Over,
    /// Adds its light, as fire and sparks do.
    Add,
}

/// Where particles begin.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum EffectFrom {
    #[default]
    Point,
    Sphere {
        radius: f32,
    },
    Box {
        size: Vec3,
    },
    /// Around the effect's Y.
    Ring {
        radius: f32,
    },
}

/// The most particles of a part.
const MOST: f32 = 100_000.0;

impl EffectPart {
    fn check(&self) -> Result<(), String> {
        let is_range = |range: Vec2| 0.0 <= range.x && range.x <= range.y;
        let is_part = |number: f32| (0.0..=1.0).contains(&number);
        let is_color = |color: &Vec4| color.min_element() >= 0.0 && color.max_element() <= 1.0;
        let picture = match &self.look {
            EffectLook::Picture { file, frames, .. } => {
                let name = file.to_lowercase();
                inside(Path::new(file))
                    && [".png", ".jpg", ".jpeg"]
                        .iter()
                        .any(|end| name.ends_with(end))
                    && frames.min_element() > 0
            }
            _ => true,
        };
        let from = match self.from {
            EffectFrom::Point => true,
            EffectFrom::Sphere { radius } | EffectFrom::Ring { radius } => radius >= 0.0,
            EffectFrom::Box { size } => size.min_element() >= 0.0,
        };
        let count = self.burst as f32 + self.rate * self.life.y;
        let rows = [
            (
                picture,
                "a Picture has a \"file\", PNG or JPEG, in the project's assets directory, and \"frames\" such as [1, 1]",
            ),
            (
                self.rate >= 0.0 && count <= MOST,
                "rate is not below 0, and no more than 100000 are there at a time",
            ),
            (
                self.look == EffectLook::Trail || count > 0.0,
                "nothing comes of it: give it a burst or a rate",
            ),
            (
                is_range(self.life) && self.life.y > 0.0,
                "life is the least and the most seconds, such as [0.5, 1]",
            ),
            (from, "a radius or size is not below 0"),
            (
                is_range(self.speed),
                "speed is the least and the most, such as [1, 3]; for the other way turn the effect",
            ),
            (
                (0.0..=180.0).contains(&self.spread),
                "spread is from 0 to 180 degrees",
            ),
            (self.drag >= 0.0, "drag is not below 0"),
            (
                !self.size.is_empty() && self.size.iter().all(|size| *size >= 0.0),
                "size has one number or more, none below 0",
            ),
            (
                is_part(self.vary) && is_part(self.lit),
                "vary and lit are from 0 to 1",
            ),
            (
                !self.color.is_empty() && self.color.iter().all(is_color),
                "color has one colour or more, each four numbers from 0 to 1, such as [[1, 0.6, 0.2, 1], [1, 0.1, 0, 0]]",
            ),
            (self.glow >= 0.0, "glow is not below 0"),
            (
                self.bounce.is_none_or(is_part),
                "bounce is from 0 to 1, or null",
            ),
        ];
        match rows.into_iter().find(|(fits, _)| !fits) {
            Some((_, right)) => Err(right.into()),
            None => Ok(()),
        }
    }

    /// How many the GPU has room for.
    fn most(&self) -> u32 {
        match self.look {
            // One a frame, on fast screens too.
            EffectLook::Trail => (self.life.y * 240.0) as u32 + 2,
            _ => self.burst + (self.rate * self.life.y * 1.1) as u32 + 2,
        }
    }

    fn meets_ground(&self) -> bool {
        match self.look {
            EffectLook::Trail => false,
            EffectLook::Spark => self.bounce.is_some(),
            _ => true,
        }
    }

    /// About how far they get.
    fn reach(&self) -> f32 {
        let from = match self.from {
            EffectFrom::Point => 0.0,
            EffectFrom::Sphere { radius } | EffectFrom::Ring { radius } => radius,
            EffectFrom::Box { size } => size.length() / 2.0,
        };
        let time = self.life.y;
        let slowed = match self.drag * time {
            0.0 => time,
            _ => (1.0 - (-self.drag * time).exp()) / self.drag,
        };
        let size = self.size.iter().copied().fold(0.0, f32::max);
        from + self.speed.y * slowed + size / 2.0
    }
}

impl EffectFile {
    fn check(&self) -> Result<(), String> {
        if self.parts.is_empty() {
            return Err("it has no parts, such as {\"parts\": [{\"burst\": 20}]}".into());
        }
        if self.seconds < 0.0 {
            return Err("seconds is not below 0".into());
        }
        let numbered = self.parts.iter().enumerate();
        for (index, part) in numbered {
            (part.check()).map_err(|error| format!("part {index}: {error}"))?;
        }
        Ok(())
    }

    /// How long its last particles live.
    fn last(&self) -> f32 {
        self.parts
            .iter()
            .map(|part| part.life.y)
            .fold(0.0, f32::max)
    }

    fn reach(&self) -> f32 {
        self.parts.iter().map(EffectPart::reach).fold(0.0, f32::max)
    }

    fn pictures(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().filter_map(|part| match &part.look {
            EffectLook::Picture { file, .. } => Some(file.as_str()),
            _ => None,
        })
    }
}

fn is_file(file: &str) -> bool {
    inside(Path::new(file)) && file.ends_with(ENDING)
}

pub fn check_component(effect: &mut Effect) -> Result<(), String> {
    // None yet: someone is about to choose it.
    match effect.file.is_empty() || is_file(&effect.file) {
        true => Ok(()),
        false => Err(format!(
            "an effect is a file's path inside the project's assets directory that ends in {ENDING}, such as \"effects/fire{ENDING}\""
        )),
    }
}

/// Refuses files that are not there or wrong.
pub fn check(
    registry: &TypeRegistry,
    project: &Path,
    components: &Components,
) -> Result<(), String> {
    let effect = components.get("Effect");
    let file = effect.and_then(|effect| effect["file"].as_str());
    match file.filter(|file| !file.is_empty()) {
        Some(file) => read(registry, project, file)
            .map(drop)
            .map_err(|error| told(file, &error)),
        None => Ok(()),
    }
}

fn read(registry: &TypeRegistry, project: &Path, file: &str) -> Result<EffectFile, ScriptError> {
    let whole = |text: String| ScriptError {
        line: None,
        column: None,
        text,
    };
    let there = |file: &str| project.join(ASSETS).join(file);
    if !is_file(file) {
        return Err(whole(format!(
            "an effect file ends in {ENDING}, inside the project's assets directory"
        )));
    }
    let text = fs::read_to_string(there(file)).map_err(|error| {
        let all = all(project);
        whole(match &close(file, all.iter().map(String::as_str))[..] {
            [] => format!("{error}; the project's effects are {all:?}"),
            close => format!("{error}; close to it are {close:?}"),
        })
    })?;
    let effect: EffectFile = author::from_text(registry, &text).map_err(|error| misread(&error))?;
    effect.check().map_err(whole)?;
    if let Some(gone) = effect.pictures().find(|file| !there(file).is_file()) {
        return Err(whole(format!("there is no file {:?}", there(gone))));
    }
    Ok(effect)
}

/// Those that the project has.
fn all(project: &Path) -> Vec<String> {
    let assets = project.join(ASSETS);
    let found = locus_cook::files(&assets, &["json"]).unwrap_or_default();
    let named = found.iter().filter_map(|path| {
        let file = path.strip_prefix(&assets).ok()?.to_str()?;
        is_file(file).then(|| file.to_owned())
    });
    named.collect()
}

/// A file that is in use, in the last version that made sense.
struct Known {
    stamp: Stamp,
    file: Arc<EffectFile>,
    /// What the GPU makes of each part, if there is one.
    parts: Vec<(Handle<EffectAsset>, Handle<Image>)>,
}

/// Whose an effect is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    /// Of an entity with an `Effect`.
    Entity(Entity),
    /// Of none: it is over when its last particle is.
    Burst,
    /// Of nobody, and not seen: its shaders are made ready before the first one is wanted.
    Rehearsal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    at: Vec3,
    turn: Quat,
}

/// An effect that plays.
struct Playing {
    owner: Owner,
    file: String,
    seed: u32,
    /// New ones come.
    on: bool,
    is_seen: bool,
    /// How often it began.
    runs: u32,
    /// Since it began, in seconds.
    clock: f32,
    now: Place,
    before: Place,
    /// What the GPU has of it: of this version of its file.
    made: Option<Made>,
}

struct Made {
    of: Arc<EffectFile>,
    /// With how many of each are to come yet.
    parts: Vec<(Entity, f32)>,
    /// Its place in the pictures that all share.
    square: Option<Square>,
    /// Where what stands around it was measured from, if it was.
    known_from: Option<Vec3>,
    corner: Vec3,
    /// Where its walls were seen from.
    eye: Vec3,
    /// How far the engine's zero moved that its living particles do not know of yet.
    shifted: Vec3,
    /// For how many frames its shaders are not ready.
    waited: u32,
}

/// What only an engine with a GPU has.
#[derive(Resource)]
struct Gpu {
    ground: Handle<Image>,
    walls: Handle<Image>,
    /// In the place of a picture where there is none.
    white: Handle<Image>,
    squares: Squares,
}

#[derive(Resource, Default)]
pub struct Effects {
    known: BTreeMap<String, Known>,
    playing: Vec<Playing>,
    /// The tick that they are at.
    tick: u64,
    /// How many `burst` there were in this game: each has other chances, and the same in every run.
    bursts: u32,
}

/// Hanabi moves particles only in frames in which some camera draws, and a headless engine has none but for pictures. So
/// this one is there for their sake, while there are any. It is on only from the end of a frame to the next one's beginning,
/// when the drawing asks for it: in between, all in the scene would be looked through for what it sees.
#[derive(Component)]
struct Driver;

fn drive(effects: Res<Effects>, mut camera: Single<&mut Camera, With<Driver>>) {
    camera.bypass_change_detection().is_active = !effects.playing.is_empty();
}

fn rest(mut camera: Single<&mut Camera, With<Driver>>) {
    camera.bypass_change_detection().is_active = false;
}

/// What that camera draws: nothing.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Nothing;

pub fn plugin(app: &mut App) {
    app.register_type::<EffectFile>().init_resource::<Effects>();
    let play_there = play.after(TransformSystems::Propagate);
    if *app.world().resource::<Screen>() == Screen::NoGpu {
        app.add_systems(PostUpdate, play_there);
        return;
    }
    app.add_plugins(HanabiPlugin).add_systems(
        PostUpdate,
        // Hanabi counts how many come, and this says it better.
        (play_there.after(EffectSystems::TickSpawners)).before(EffectSystems::CompileEffects),
    );
    app.add_systems(First, rest).add_systems(Last, drive);
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let nowhere = RenderTarget::Image(images.add(picture::canvas(UVec2::ONE)).into());
    let rooms = Rooms::new(&mut images);
    let [ground, walls] = ground::FORMS.map(|of| images.add(ground::picture(of)));
    let gpu = Gpu {
        ground,
        walls,
        white: images.add(Image::new_fill(
            Extent3d::default(),
            TextureDimension::D2,
            &[255; 4],
            TextureFormat::Rgba8UnormSrgb,
            default(),
        )),
        squares: Squares::default(),
    };
    app.insert_resource(gpu)
        .insert_resource(rooms)
        .add_plugins(light::plugin);
    app.world_mut().spawn((
        (Shutter, Driver),
        Camera::default(),
        CameraRenderGraph::new(Nothing),
        Projection::default(),
        nowhere,
    ));
    app.sub_app_mut(RenderApp).init_schedule(Nothing);
    // It goes by our clock.
    (app.world_mut().resource_mut::<Time<EffectSimulation>>()).set_relative_speed(0.0);
}

/// Whether particles are drawn. Then each tick is to be a frame.
pub fn is_drawn(world: &mut World) -> bool {
    let mut playing = world.resource::<Effects>().playing.iter();
    let is_burst = playing.any(|one| one.owner == Owner::Burst);
    world.contains_resource::<Gpu>() && (is_burst || users(world) > 0)
}

impl Effect {
    /// Whether it plays all the time, by its entity and not by a signal.
    fn stays(&self) -> bool {
        !self.file.is_empty() && self.when.is_empty()
    }
}

/// Whether the effect of an entity waits for this signal.
pub fn waits(world: &World, entity: Entity, signal: &str) -> bool {
    let effect = world.get::<Effect>(entity);
    effect.is_some_and(|effect| effect.on && !effect.file.is_empty() && effect.when == signal)
}

/// Plays it where the entity is, or where its data say that it happened.
pub fn hears(world: &mut World, entity: Entity, signal: &str, data: &serde_json::Value) {
    if !waits(world, entity, signal) {
        return;
    }
    let own = cameras::place(world, entity);
    let normal = data.get("normal").cloned();
    let normal: Option<[f32; 3]> = normal.and_then(|normal| serde_json::from_value(normal).ok());
    let at = signal::place(world, data).unwrap_or(own.translation());
    let up = normal.map_or(*own.up(), Vec3::from);
    let file = world.get::<Effect>(entity).expect("it waits").file.clone();
    if let Err(error) = burst(world, &file, at, up) {
        signal::tell(world, error.to_string());
    }
}

fn users(world: &mut World) -> usize {
    let mut found = world.query::<&Effect>();
    (found.iter(world)).filter(|effect| effect.stays()).count()
}

/// After so many frames something is wrong with a shader, and nobody waits for it any longer.
const PATIENCE: u32 = 600;

/// Whether all that play have their shaders, so that none comes later than in another run.
pub fn is_ready(world: &mut World) -> bool {
    if !world.contains_resource::<Gpu>() {
        return true;
    }
    let users = users(world);
    let effects = world.resource::<Effects>();
    let begun = |one: &&Playing| matches!(one.owner, Owner::Entity(_));
    let is_ready = |one: &Playing| match &one.made {
        Some(made) => made.waited == PATIENCE || made.is_ready(world),
        // A file that says nothing has nothing to wait for.
        None => (effects.known.get(&one.file)).is_some_and(|known| known.parts.is_empty()),
    };
    effects.playing.iter().filter(begun).count() == users && effects.playing.iter().all(is_ready)
}

impl Made {
    fn is_ready(&self, world: &World) -> bool {
        self.parts.iter().all(|(part, _)| {
            (world.get::<CompiledParticleEffect>(*part)).is_some_and(|part| part.is_ready())
        })
    }
}

/// Plays a file once, at a place and along a direction.
pub fn burst(world: &mut World, file: &str, at: Vec3, direction: Vec3) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    if mode == Mode::Edit {
        return Err(CommandError::WrongMode(mode));
    }
    let turn = Dir3::new(direction).map_err(|_| {
        CommandError::BadValue("the direction can't be zero; [0, 1, 0] is up".into())
    })?;
    let registry = world.resource::<AppTypeRegistry>().clone();
    world.resource_scope(|world, mut effects: Mut<Effects>| {
        // A script does this often; the disk is asked only for a file that is new.
        if !effects.known.contains_key(file) {
            let project = world.resource::<Project>().0.clone();
            read(&registry.read(), &project, file)
                .map_err(|error| CommandError::BadValue(told(file, &error)))?;
        }
        effects.bursts += 1;
        let place = Place {
            at,
            turn: Quat::from_rotation_arc(Vec3::Y, *turn),
        };
        let seed = effects.bursts;
        effects
            .playing
            .push(Playing::new(Owner::Burst, file.into(), seed, place));
        Ok(())
    })
}

/// For a game that begins: has the shaders of all effects made before the first is seen.
pub fn rehearse(world: &mut World) {
    if !world.contains_resource::<Gpu>() {
        return;
    }
    let files = all(&world.resource::<Project>().0);
    let mut effects = world.resource_mut::<Effects>();
    let rehearsed = files.into_iter().map(|file| {
        let mut one = Playing::new(Owner::Rehearsal, file, 0, Place::default());
        one.on = false;
        one
    });
    effects.playing.extend(rehearsed);
}

/// The engine's zero has moved: all that is in its space goes along.
pub fn move_by(world: &mut World, by: Vec3) {
    for one in &mut world.resource_mut::<Effects>().playing {
        one.now.at += by;
        one.before.at += by;
        if let Some(made) = &mut one.made {
            made.corner += by;
            made.eye += by;
            made.shifted += by;
            if let Some(from) = &mut made.known_from {
                *from += by;
            }
        }
    }
}

/// For a game that has ended.
pub fn end(world: &mut World) {
    world.resource_scope(|world, mut effects: Mut<Effects>| {
        for one in std::mem::take(&mut effects.playing) {
            one.clear(world);
        }
        effects.bursts = 0;
    });
}

impl Playing {
    fn new(owner: Owner, file: String, seed: u32, place: Place) -> Self {
        Self {
            owner,
            file,
            seed,
            on: true,
            is_seen: true,
            runs: 0,
            clock: 0.0,
            now: place,
            before: place,
            made: None,
        }
    }

    /// Takes away what the GPU has of it.
    fn clear(mut self, world: &mut World) {
        self.unmake(world);
    }

    fn unmake(&mut self, world: &mut World) {
        let Some(made) = self.made.take() else {
            return;
        };
        for (part, _) in made.parts {
            world.despawn(part);
        }
        if let Some(square) = made.square {
            world.resource_mut::<Gpu>().squares.give_back(square);
        }
    }

    /// Whether new ones come at a rate.
    fn flows(&self, file: &EffectFile) -> bool {
        self.on && (self.owner != Owner::Burst || self.clock < file.seconds)
    }
}

/// How much time went by for the effects since the last frame.
fn passed(world: &World, last: &mut u64) -> f32 {
    let game = world.resource::<Game>();
    let ticks = game.tick().saturating_sub(*last);
    *last = game.tick();
    match game.mode() {
        // Smoother than by whole ticks.
        Mode::Playing if mode::ticking(world) && !interface::stops(world) => {
            world.resource::<Time<Virtual>>().delta_secs()
        }
        Mode::Playing | Mode::Paused => (ticks as f64 / TICK_HZ) as f32,
        // Who makes a scene wants to see its fires burn. A picture for an agent is to be the same every time.
        Mode::Edit if *world.resource::<Screen>() == Screen::Editor => {
            world.resource::<Time<Real>>().delta_secs()
        }
        Mode::Edit => 0.0,
    }
}

/// Once a frame, when all is in its place.
fn play(world: &mut World) {
    world.resource_scope(|world, mut effects: Mut<Effects>| {
        let Effects {
            known,
            playing,
            tick,
            ..
        } = &mut *effects;
        let dt = passed(world, tick);
        follow_entities(world, playing, dt);
        refresh(world, known, playing);
        if let Some(mut rooms) = world.get_resource_mut::<Rooms>() {
            rooms.clear();
        }
        for one in &mut *playing {
            if let Some(known) = known.get(&one.file) {
                go_on(world, one, known, dt);
            }
        }
        let (stay, over) = std::mem::take(playing).into_iter().partition(|one| {
            let file = known.get(&one.file).map(|known| &known.file);
            match one.owner {
                Owner::Entity(_) => true,
                Owner::Burst => file.is_some_and(|file| one.clock <= file.seconds + file.last()),
                Owner::Rehearsal => (one.made.as_ref())
                    .is_some_and(|made| made.waited < PATIENCE && !made.is_ready(world)),
            }
        });
        *playing = stay;
        over.into_iter().for_each(|one: Playing| one.clear(world));
        if let Some(mut time) = world.get_resource_mut::<Time<EffectSimulation>>() {
            time.advance_by(Duration::from_secs_f32(dt));
        }
    });
}

/// Brings those of entities to what their components say.
fn follow_entities(world: &mut World, playing: &mut Vec<Playing>, dt: f32) {
    let mut found = world.query::<(Entity, &Effect, &GlobalTransform, &InheritedVisibility)>();
    let wanted: BTreeMap<Entity, (Effect, Place, bool)> = (found.iter(world))
        .filter(|(_, effect, ..)| effect.stays())
        .map(|(entity, effect, place, seen)| {
            let (_, turn, at) = place.to_scale_rotation_translation();
            (entity, (effect.clone(), Place { at, turn }, seen.get()))
        })
        .collect();
    let mut left = wanted.clone();
    let (stay, gone): (Vec<Playing>, Vec<Playing>) =
        std::mem::take(playing)
            .into_iter()
            .partition(|one| match one.owner {
                Owner::Entity(entity) => wanted.get(&entity).is_some_and(|(effect, ..)| {
                    effect.file == one.file
                        && effect.seed == one.seed
                        && left.remove(&entity).is_some()
                }),
                Owner::Burst | Owner::Rehearsal => true,
            });
    gone.into_iter().for_each(|one| one.clear(world));
    *playing = stay;
    for one in &mut *playing {
        let Owner::Entity(entity) = one.owner else {
            one.before = one.now;
            continue;
        };
        let (effect, place, is_seen) = &wanted[&entity];
        if effect.on && !one.on {
            one.runs += 1;
            one.clock = 0.0;
            // It was elsewhere when it was turned off.
            one.now = *place;
            if let Some(made) = &mut one.made {
                made.begin();
            }
        }
        // Moved while time stands still, it goes that way in the next tick.
        if dt > 0.0 {
            (one.before, one.now) = (one.now, *place);
        }
        (one.on, one.is_seen) = (effect.on, *is_seen);
    }
    for (entity, (effect, place, is_seen)) in left {
        let mut new = Playing::new(Owner::Entity(entity), effect.file, effect.seed, place);
        (new.on, new.is_seen) = (effect.on, is_seen);
        playing.push(new);
    }
}

/// Reads the files anew that changed, and those that came into use.
fn refresh(world: &mut World, known: &mut BTreeMap<String, Known>, playing: &[Playing]) {
    let used: BTreeSet<&String> = playing.iter().map(|one| &one.file).collect();
    known.retain(|file, _| used.contains(file));
    let project = world.resource::<Project>().0.clone();
    let registry = world.resource::<AppTypeRegistry>().clone();
    for file in used {
        let now = stamp(&project, &format!("{ASSETS}{file}"));
        let old = known.get_mut(file);
        if old.as_ref().is_some_and(|old| old.stamp == now) {
            continue;
        }
        let new = read(&registry.read(), &project, file);
        match (new, old) {
            (Ok(new), _) => {
                let known_now = Known {
                    stamp: now,
                    parts: parts(world, file, &new),
                    file: Arc::new(new),
                };
                known.insert(file.clone(), known_now);
            }
            (Err(error), Some(old)) => {
                old.stamp = now;
                let text = format!("{}. It stays as it was", told(file, &error));
                server::say(world, Level::Error, file, text);
            }
            // Refused when it was put there; gone or broken since.
            (Err(error), None) => {
                let nothing = Known {
                    stamp: now,
                    file: Arc::default(),
                    parts: Vec::new(),
                };
                known.insert(file.clone(), nothing);
                let text = format!("{}. It shows nothing", told(file, &error));
                server::say(world, Level::Error, file, text);
            }
        }
    }
}

/// What the GPU makes of a file.
fn parts(
    world: &mut World,
    file: &str,
    of: &EffectFile,
) -> Vec<(Handle<EffectAsset>, Handle<Image>)> {
    let Some(gpu) = world.get_resource::<Gpu>() else {
        return Vec::new();
    };
    let white = gpu.white.clone();
    let server = world.resource::<AssetServer>().clone();
    let mut assets = world.resource_mut::<Assets<EffectAsset>>();
    let make = |(index, part): (usize, &EffectPart)| {
        let picture = match &part.look {
            EffectLook::Picture { file, .. } => server.load(file.clone()),
            _ => white.clone(),
        };
        (
            assets.add(look::asset(format!("{file} {index}"), part)),
            picture,
        )
    };
    of.parts.iter().enumerate().map(make).collect()
}

impl Made {
    /// Another `burst` is to come.
    fn begin(&mut self) {
        for ((_, owed), part) in self.parts.iter_mut().zip(&self.of.parts) {
            *owed += part.burst as f32;
        }
    }

    fn new(world: &mut World, known: &Known, is_on: bool) -> Self {
        let gpu = world.resource::<Gpu>();
        let (ground, walls) = (gpu.ground.clone(), gpu.walls.clone());
        let [light, lean, haze] = world.resource::<Rooms>().pictures.clone();
        let spawn = |(asset, picture): &(Handle<EffectAsset>, Handle<Image>)| {
            let settings = world.resource::<Assets<EffectAsset>>().get(asset);
            let spawner = EffectSpawner::new(&settings.expect("kept by its handle").spawner);
            let made = world.spawn((
                ParticleEffect::new(asset.clone()),
                EffectMaterial {
                    images: [&ground, picture, &walls, &light, &lean, &haze]
                        .map(Handle::clone)
                        .into(),
                },
                EffectProperties::default(),
                spawner,
            ));
            (made.id(), 0.0)
        };
        let mut made = Self {
            of: known.file.clone(),
            parts: known.parts.iter().map(spawn).collect(),
            square: None,
            known_from: None,
            corner: Vec3::ZERO,
            eye: Vec3::ZERO,
            shifted: Vec3::ZERO,
            waited: 0,
        };
        if is_on {
            made.begin();
        }
        made
    }
}

fn go_on(world: &mut World, one: &mut Playing, known: &Known, dt: f32) {
    let flows = one.flows(&known.file);
    one.clock += dt;
    if known.parts.is_empty() {
        return;
    }
    if (one.made.as_ref()).is_some_and(|made| !Arc::ptr_eq(&made.of, &known.file)) {
        one.unmake(world);
    }
    let is_new = one.made.is_none();
    let mut made = (one.made.take()).unwrap_or_else(|| Made::new(world, known, one.on));
    if is_new {
        one.before = one.now;
    } else if flows {
        let went = one.before != one.now;
        for ((_, owed), part) in made.parts.iter_mut().zip(&made.of.parts) {
            *owed += match part.look {
                EffectLook::Trail => f32::from(dt > 0.0 && went),
                _ => part.rate * dt,
            };
        }
    }
    // With as many at a time as there are squares, the others fall through all, and only the sky lights them.
    if made.square.is_none() && one.owner != Owner::Rehearsal {
        made.square = world.resource_mut::<Gpu>().squares.take();
    }
    look_around(world, one, &mut made);
    let is_ready = made.is_ready(world);
    if !is_ready && made.waited < PATIENCE {
        made.waited += 1;
        if made.waited == PATIENCE {
            let text = "the GPU does not get it ready, so it is not to be seen";
            server::say(world, Level::Error, &one.file, text.into());
        }
    }
    let ask = ask(world, one, &made);
    made.shifted = Vec3::ZERO;
    for (index, (part, owed)) in made.parts.iter_mut().enumerate() {
        let come = match is_ready {
            true => owed.floor(),
            false => 0.0,
        };
        *owed -= come;
        let ask = Ask {
            seed: ask.seed ^ (index as u32) << 24,
            ..ask
        };
        let seen = match one.is_seen {
            true => Visibility::Inherited,
            false => Visibility::Hidden,
        };
        let place = Transform::from_translation(one.now.at);
        let mut part = world.entity_mut(*part);
        part.insert((place, GlobalTransform::from(place), seen));
        (part.get_mut::<EffectSpawner>().expect("spawned with it")).spawn_count = come as u32;
        let mut properties = (part.get_mut::<EffectProperties>()).expect("spawned with it");
        for (name, value) in ask.values() {
            properties.set(name, value);
        }
    }
    one.made = Some(made);
}

/// How far around it an effect knows the ground, in metres.
fn wide(file: &EffectFile) -> f32 {
    file.reach().clamp(1.0, 5.0)
}

/// Has the ground and the walls measured for an effect, and again where it goes. They bounce on them, and clouds fade out
/// before the ground.
fn look_around(world: &mut World, one: &Playing, made: &mut Made) {
    let Some(square) = &made.square else {
        return;
    };
    let wide = wide(&made.of);
    let still = |from: Vec3| from.distance(one.now.at) < wide / 4.0;
    if made.known_from.is_some_and(still) || !made.of.parts.iter().any(EffectPart::meets_ground) {
        return;
    }
    let gpu = world.resource::<Gpu>();
    let (ground, walls) = (gpu.ground.clone(), gpu.walls.clone());
    made.corner = ground::measure(world, &ground, square, one.now.at, wide);
    made.known_from = Some(one.now.at);
    if made.of.parts.iter().any(|part| part.bounce.is_some()) {
        // From a little above what it may come out of.
        made.eye = one.now.at + one.now.turn * Vec3::Y * 0.05;
        ground::measure_walls(world, &walls, square, made.eye, made.of.reach().min(30.0));
    }
}

fn ask(world: &mut World, one: &Playing, made: &Made) -> Ask {
    let turn = |place: Place| Vec4::from(place.turn);
    let reach = made.of.reach().max(0.5);
    let room = made.square.as_ref().map_or(Vec4::ZERO, |square| {
        (world.resource_mut::<Rooms>()).add(square.0, one.now.at, reach)
    });
    Ask {
        seed: one.seed.wrapping_mul(7919) ^ one.runs,
        clock: one.clock,
        at: one.now.at,
        turn: turn(one.now),
        before: one.before.at,
        shifted: made.shifted,
        turn_before: turn(one.before),
        // What a white thing sends on of it.
        sky: match made.of.parts.iter().any(|part| part.lit > 0.0) {
            true => environment::from_all_sides(world),
            false => Vec3::ZERO,
        },
        room,
        square: made.square.as_ref().map_or(0.0, |square| square.0 as f32),
        patch_from: made.corner,
        patch_cell: match made.known_from {
            Some(_) => 2.0 * wide(&made.of) / ground::PATCH as f32,
            None => 0.0,
        },
        eye: made.eye,
    }
}

/// The answer to the `Effects` command.
pub fn list(world: &mut World) -> Listed {
    let project = world.resource::<Project>().0.clone();
    let mut users: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for file in all(&project) {
        users.insert(file, Vec::new());
    }
    let mut found = world.query::<(&SceneId, &Effect)>();
    for (id, effect) in found
        .iter(world)
        .filter(|(_, effect)| !effect.file.is_empty())
    {
        users.entry(effect.file.clone()).or_default().push(id.0);
    }
    let registry = world.resource::<AppTypeRegistry>().read();
    let files = users.into_iter().map(|(file, mut entities)| {
        entities.sort_unstable();
        locus_protocol::EffectFile {
            error: read(&registry, &project, &file).err(),
            file,
            entities,
        }
    });
    let origin = world.resource::<Origin>().0;
    let effects = world.resource::<Effects>();
    let playing = effects.playing.iter().filter_map(|one| {
        let id = match one.owner {
            Owner::Entity(entity) => Some(world.get::<SceneId>(entity)?.0),
            Owner::Burst => None,
            Owner::Rehearsal => return None,
        };
        let file = effects.known.get(&one.file).map(|known| &known.file);
        Some(locus_protocol::Playing {
            id,
            file: one.file.clone(),
            at: (one.now.at + origin).into(),
            seconds: one.clock,
            flows: file.is_none_or(|file| one.flows(file)),
        })
    });
    Listed {
        files: files.collect(),
        playing: playing.collect(),
        schema: form(&registry),
        default: author::to_json(&registry, &EffectFile::default()),
        part: author::to_json(&registry, &EffectPart::default()),
    }
}

/// The schema of an effect file.
pub fn form(registry: &TypeRegistry) -> serde_json::Value {
    schema(registry, TypeId::of::<EffectFile>())
}

/// For a picture of one: how far it gets, and the tick at which there is most to see.
pub fn at_its_height(world: &World, file: &str) -> Option<(f32, u32)> {
    let registry = world.resource::<AppTypeRegistry>().read();
    let effect = read(&registry, &world.resource::<Project>().0, file).ok()?;
    let when = |part: &EffectPart| match part.rate {
        // Most is to be seen of a burst while it is young.
        0.0 => 0.25 * part.life.y,
        _ => part.life.y,
    };
    let seconds = effect.parts.iter().map(when).fold(0.0, f32::max).min(5.0);
    Some((effect.reach(), (f64::from(seconds) * TICK_HZ).ceil() as u32))
}
