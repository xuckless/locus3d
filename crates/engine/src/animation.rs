//! Animations: the actions in a model's file, played on its nodes, by name or by a graph (`graph`). The pose at a tick
//! follows from the files, the ticks and what `AnimationState` holds, never from what is loaded or drawn, so it is the same
//! in every run. That is why this is not Bevy's animation player, whose state is spread over its own graph and the frames.

pub mod matching;
pub mod pose;
pub mod posing;
mod rig;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::sync::Arc;

use avian3d::prelude::{AngularVelocity, LinearVelocity, RigidBody};
use bevy::gltf::gltf;
use bevy::gltf::gltf::animation::util::ReadOutputs;
use bevy::gltf::gltf::animation::{Interpolation, Property};
use bevy::gltf::gltf::buffer::Source as Buffer;
use bevy::math::Affine3A;
use bevy::mesh::morph::MorphWeights;
use bevy::prelude::*;
use bevy::tasks::ComputeTaskPool;
use bevy_transform_interpolation::prelude::{RotationInterpolation, TranslationInterpolation};
use locus_protocol::{Animation as About, Components, Id};
use matching::{Body, Fading, Matched, Shifts};
use rig::Rig;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::bones::Found;
use crate::cameras::{place, place_below};
use crate::character::{self, Drive, Steer};
use crate::data_file::{self, Files};
use crate::graph::{self, AnimationGraph, Graph, Layer, Point, State, Transition};
use crate::ids::SceneId;
use crate::instance::{self, Templates};
use crate::{execute, feet, jiggle, model, ragdoll, signal};

/// Plays an action of the entity's `Model` while the game runs, by its name in Blender; `animations` lists them. A new name
/// starts from the beginning. For more than one after the other there is `AnimationGraph`.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Animation {
    pub name: String,
    /// 1 as it was made, 0 to hold still.
    pub speed: f32,
    /// Begins again at its end, and otherwise keeps its last pose.
    pub looped: bool,
    /// How many seconds a new name takes to come in over the old one.
    pub fade: f32,
    pub root_motion: RootMotion,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            name: String::new(),
            speed: 1.0,
            looped: true,
            fade: graph::FADE,
            root_motion: RootMotion::default(),
        }
    }
}

/// Where the way goes that an action's root bone makes over the ground: the topmost bone that it moves.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum RootMotion {
    /// The mesh goes it, and the entity stays.
    #[default]
    Mesh,
    /// The entity goes it, a body by its velocity, and turns with it. On a `Character` or below one, that walks it: its
    /// `Steer` is driven. Up and down stay with the mesh.
    Entity,
    /// Nobody by itself: the `velocity` and `turn` of `AnimationState` tell it, for a script or a controller to use.
    Told,
}

/// How far a model is in what it plays. The engine puts it beside an `Animation` or `AnimationGraph` when the game
/// begins. All that a pose follows from is here and in the files.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct AnimationState {
    /// Those of the graph, in its order. An `Animation` has one.
    pub layers: Vec<LayerState>,
    /// Of the root motion in this tick, in metres a second along the axes of the world.
    pub velocity: Vec3,
    /// The same about the entity's up, in radians a second.
    pub turn: f32,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct LayerState {
    pub name: String,
    /// The first is the state it is in, or the name of the `Animation`. Those after it are fading out.
    pub playing: Vec<Playing>,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Playing {
    pub state: String,
    /// How much of the way is over, from 0 to 1.
    pub over: f64,
    /// For how many seconds it has been coming in, of the `fade` that takes.
    pub since: f32,
    pub fade: f32,
    /// The one after it keeps to the same part of the way.
    pub in_step: bool,
    pub speed: f32,
    pub looped: bool,
    pub root_motion: RootMotion,
    /// Of a state with `matching`: which action and moment it is at.
    pub matched: Option<Matched>,
}

impl AnimationState {
    /// Whether a foot is on the ground, by its bone, if motion matching knows.
    pub fn is_down(&self, foot: &str) -> Option<bool> {
        let playing = self.layers.first()?.playing.first()?;
        playing.matched.as_ref()?.down.get(foot).copied()
    }
}

impl Playing {
    /// How much it covers those after it.
    fn cover(&self) -> f32 {
        let part = (self.since / self.fade).min(1.0);
        match self.fade > 0.0 {
            true => part * part * (3.0 - 2.0 * part),
            false => 1.0,
        }
    }

    /// Takes over what the state says of itself.
    fn follow(&mut self, state: &State) {
        self.speed = state.speed;
        self.looped = state.looped;
        self.root_motion = state.root_motion;
    }
}

pub fn check_animation(animation: &mut Animation) -> Result<(), String> {
    match animation.speed >= 0.0 && animation.fade >= 0.0 {
        true => Ok(()),
        false => Err("an animation's speed and fade are 0 or more".into()),
    }
}

/// Refuses an entity that would play or move what its model does not have.
pub fn check(templates: &Templates, project: &Path, components: &Components) -> Result<(), String> {
    feet::check(templates, components)?;
    jiggle::check(templates, components)?;
    ragdoll::check(templates, components)?;
    let said = |component: &str, field: &str| {
        let value = components.get(component)?[field].as_str();
        value.filter(|name| !name.is_empty())
    };
    let (name, file) = (said("Animation", "name"), said("AnimationGraph", "file"));
    let graph = match (name, file) {
        (None, None) => return Ok(()),
        (Some(_), Some(_)) => {
            return Err("an entity has an Animation or an AnimationGraph, not both".into());
        }
        (_, file) => file
            .map(|file| data_file::read::<Graph>(project, file))
            .transpose()?,
    };
    let path = components.get("Model").and_then(|path| path.as_str());
    let model = path.map(model::name_of).unwrap_or_default();
    let clips = (templates.clips(&model)).ok_or("an Animation or AnimationGraph plays what the Model of its own entity has: put it on the entity with the Model, and take it off first")?;
    let clips = clips.iter().map(|clip| clip.about.name.as_str());
    let Some(graph) = graph else {
        return graph::known("animation", name.unwrap_or_default(), clips);
    };
    let given = &components["AnimationGraph"]["parameters"];
    (given.as_object().into_iter().flatten())
        .try_for_each(|(name, _)| graph.check_parameter(name))?;
    (graph.actions()).try_for_each(|action| graph::known("animation", action, clips.clone()))?;
    match graph
        .bones()
        .find(|bone| !templates.has_node(&model, model::key(bone)))
    {
        None => Ok(()),
        Some(bone) => {
            let names = templates.node_names(&model);
            Err(format!("the model has no bone {bone:?}; it has {names:?}"))
        }
    }
}

/// An action as the file holds it.
pub struct Clip {
    pub about: About,
    tracks: Vec<Arc<Track>>,
    /// What its file says happens in it.
    events: Vec<Event>,
    /// The topmost node it moves, and which tracks do.
    root: Option<Id>,
    root_tracks: Vec<usize>,
}

/// A moment of an action that has a name: a pose marker in Blender.
#[derive(Deserialize)]
struct Event {
    name: String,
    seconds: f64,
}

/// How one property of a node moves.
struct Track {
    /// The node's id in the file.
    node: Id,
    property: Property,
    form: Interpolation,
    times: Vec<f32>,
    /// Of every key in turn; with splines each has its two tangents around it.
    values: Vec<f32>,
    /// How many numbers a value has.
    wide: usize,
}

impl Track {
    /// One of the numbers of a key: with splines 0 is the tangent that comes in, 1 the value and 2 the tangent that goes out.
    fn key(&self, key: usize, which: usize) -> &[f32] {
        let row = match self.form {
            Interpolation::CubicSpline => key * 3 + which,
            Interpolation::Linear | Interpolation::Step => key,
        };
        &self.values[row * self.wide..][..self.wide]
    }

    fn at(&self, seconds: f32) -> Vec<f32> {
        let mut value = vec![0.0; self.wide];
        self.read(seconds, &mut 0, &mut value);
        value
    }

    /// Its value at a time. `next` is the key after the time that was asked for last: that is near the one to be found.
    fn read(&self, seconds: f32, next: &mut usize, value: &mut [f32]) {
        let is_after = |key: usize| self.times.get(key).is_none_or(|time| *time > seconds);
        let is_next = |key: &usize| is_after(*key) && (*key == 0 || !is_after(key - 1));
        let near = [*next, *next + 1].into_iter().find(is_next);
        *next = near.unwrap_or_else(|| self.times.partition_point(|time| *time <= seconds));
        let next = *next;
        let last = next.saturating_sub(1);
        if next == 0 || next == self.times.len() || self.form == Interpolation::Step {
            return value.copy_from_slice(self.key(last, 1));
        }
        let span = self.times[next] - self.times[last];
        let part = (seconds - self.times[last]) / span;
        let (from, to) = (self.key(last, 1), self.key(next, 1));
        if self.form == Interpolation::CubicSpline {
            let (square, cube) = (part * part, part * part * part);
            let (out, into) = (self.key(last, 2), self.key(next, 0));
            for (index, value) in value.iter_mut().enumerate() {
                *value = from[index] * (2.0 * cube - 3.0 * square + 1.0)
                    + out[index] * span * (cube - 2.0 * square + part)
                    + to[index] * (3.0 * square - 2.0 * cube)
                    + into[index] * span * (cube - square);
            }
            return;
        }
        if self.property == Property::Rotation {
            let turn = Quat::from_slice(from).slerp(Quat::from_slice(to), part);
            return value.copy_from_slice(&turn.to_array());
        }
        for (value, (from, to)) in value.iter_mut().zip(from.iter().zip(to)) {
            *value = from.lerp(*to, part);
        }
    }
}

/// The actions of a file. `key` gives the id of a node of the scene.
pub fn read(
    project: &Path,
    file: &str,
    bytes: &[u8],
    gltf: &gltf::Gltf,
    key: impl Fn(usize) -> Option<Id>,
) -> Result<Vec<Arc<Clip>>, String> {
    if gltf.animations().len() == 0 {
        return Ok(Vec::new());
    }
    let source = locus_cook::Source::open(project, file, bytes)?;
    let buffers = gltf.buffers().map(|buffer| match buffer.source() {
        Buffer::Bin => Ok(source.blob.as_ref().into()),
        Buffer::Uri(uri) => source.uri(uri),
    });
    let buffers = buffers.collect::<Result<Vec<_>, _>>()?;
    let mut parents = vec![None; gltf.nodes().len()];
    for node in gltf.nodes() {
        for child in node.children() {
            parents[child.index()] = Some(node.index());
        }
    }
    let clip = |animation: gltf::Animation| {
        let name = animation.name().map(str::to_owned);
        let name = name.unwrap_or_else(|| format!("Animation{}", animation.index()));
        let mut tracks = Vec::new();
        for channel in animation.channels() {
            // One of another scene.
            let Some(node) = key(channel.target().node().index()) else {
                continue;
            };
            let reader = channel.reader(|buffer| buffers.get(buffer.index()).map(|data| &**data));
            let read = reader.read_inputs().zip(reader.read_outputs());
            let (times, values) =
                read.ok_or_else(|| format!("the animation {name:?} is not whole"))?;
            let times: Vec<f32> = times.collect();
            let (values, wide): (Vec<f32>, _) = match values {
                ReadOutputs::Translations(all) | ReadOutputs::Scales(all) => {
                    (all.flatten().collect(), Some(3))
                }
                ReadOutputs::Rotations(all) => (all.into_f32().flatten().collect(), Some(4)),
                ReadOutputs::MorphTargetWeights(all) => (all.into_f32().collect(), None),
            };
            let form = channel.sampler().interpolation();
            let rows = match form {
                Interpolation::CubicSpline => times.len() * 3,
                Interpolation::Linear | Interpolation::Step => times.len(),
            };
            // A mesh has as many weights as it has shapes.
            let wide = wide.unwrap_or(values.len() / rows.max(1));
            if rows == 0 || values.len() != rows * wide {
                return Err(format!("the animation {name:?} has keys without values"));
            }
            tracks.push(Arc::new(Track {
                node,
                property: channel.target().property(),
                form,
                times,
                values,
                wide,
            }));
        }
        let moved: BTreeSet<usize> = (animation.channels())
            .map(|channel| channel.target().node().index())
            .collect();
        let topmost = |index: &usize| {
            let mut above = parents[*index];
            while let Some(parent) = above {
                if moved.contains(&parent) {
                    return false;
                }
                above = parents[parent];
            }
            true
        };
        // Of several, the one that the most hangs on.
        let tops = moved.iter().copied().filter(topmost).rev();
        let root = tops.max_by_key(|top| {
            let above = |index: usize| std::iter::successors(Some(index), |index| parents[*index]);
            (0..parents.len())
                .filter(|index| above(*index).any(|index| index == *top))
                .count()
        });
        let extras: Option<Value> =
            (animation.extras().as_ref()).and_then(|raw| serde_json::from_str(raw.get()).ok());
        let events = extras.map(|mut extras| extras["locus"]["events"].take());
        let events = events
            .filter(|events| !events.is_null())
            .map(serde_json::from_value);
        let events = (events.transpose())
            .map_err(|error| format!("the events of the animation {name:?}: {error}"))?;
        let ends = tracks.iter().filter_map(|track| track.times.last());
        let seconds = ends.copied().fold(0.0, f32::max);
        let about = About { name, seconds };
        let root = root.and_then(&key);
        let of_root = |(_, track): &(usize, &Arc<Track>)| Some(track.node) == root;
        Ok(Arc::new(Clip {
            about,
            root,
            root_tracks: (tracks.iter().enumerate())
                .filter(of_root)
                .map(|(index, _)| index)
                .collect(),
            tracks,
            events: events.unwrap_or_default(),
        }))
    };
    gltf.animations().map(clip).collect()
}

/// A property of a node: the node's id in the file, and the place of the property in `PROPERTIES`.
type Part = (Id, usize);

pub fn plugin(app: &mut App) {
    app.init_resource::<Files<Graph>>()
        .init_resource::<matching::Databases>()
        // Before the scripts, so that they find the pose of this tick and have the last word on it.
        .add_systems(FixedPreUpdate, play)
        .add_systems(
            PreUpdate,
            (data_file::refresh::<Graph>, matching::prepare)
                .chain()
                .before(execute::work),
        )
        .add_observer(|gone: On<Remove<Animation>>, mut commands: Commands| {
            commands.entity(gone.entity).queue_silenced(end);
        })
        .add_observer(|gone: On<Remove<AnimationGraph>>, mut commands: Commands| {
            commands.entity(gone.entity).queue_silenced(end);
        });
}

/// Leaves the model as it was before it played.
fn end(mut entity: EntityWorldMut) {
    let (id, model) = (entity.get::<SceneId>().map(|id| id.0), entity.id());
    let rig = entity.take::<Rig>();
    entity.remove::<AnimationState>();
    if let (Some(mut rig), Some(id)) = (rig, id) {
        entity.world_scope(|world| {
            rig.follow(model::live_nodes(world, id, model));
            rig.end(world, model);
        });
    }
}

const PROPERTIES: [Property; 4] = [
    Property::Translation,
    Property::Rotation,
    Property::Scale,
    Property::MorphTargetWeights,
];
const ROTATION: usize = 1;

fn part(node: Id, property: Property) -> Part {
    let place = PROPERTIES.iter().position(|known| *known == property);
    (node, place.expect("all are there"))
}

/// What a node has of a property.
fn take(world: &World, node: Found, property: Property) -> Option<Vec<f32>> {
    let place = node.transform(world);
    Some(match property {
        Property::Translation => place?.translation.to_array().to_vec(),
        Property::Rotation => place?.rotation.to_array().to_vec(),
        Property::Scale => place?.scale.to_array().to_vec(),
        Property::MorphTargetWeights => {
            let weights = world.get::<MorphWeights>(node.whole()?)?;
            weights.weights().to_vec()
        }
    })
}

/// Puts one property of a node into its place. The weights of shapes have none there.
fn put(place: &mut Transform, property: Property, value: &[f32]) {
    match property {
        Property::Translation => place.translation = Vec3::from_slice(value),
        Property::Rotation => place.rotation = Quat::from_slice(value).normalize(),
        Property::Scale => place.scale = Vec3::from_slice(value),
        Property::MorphTargetWeights => {}
    }
}

fn put_weights(world: &mut World, node: Entity, value: &[f32]) {
    if let Some(mut weights) = world.get_mut::<MorphWeights>(node)
        && weights.weights().len() == value.len()
    {
        weights.weights_mut().copy_from_slice(value);
    }
}

/// Adds a part of a value to a sum. A rotation has two signs; the one nearer to the sum is meant.
fn add(sum: &mut [f32], value: &[f32], much: f32, property: usize) {
    let dot: f32 = sum.iter().zip(value).map(|(sum, value)| sum * value).sum();
    let much = if property == ROTATION && dot < 0.0 {
        -much
    } else {
        much
    };
    for (sum, value) in sum.iter_mut().zip(value) {
        *sum += value * much;
    }
}

/// A clip as it is in this tick.
struct Cast {
    clip: Arc<Clip>,
    /// How much of the way is over.
    over: f64,
    /// How much it counts in its layer.
    weight: f32,
    /// Where its root bone is without its way over the ground, as the one above it sees it. None: that stays in the pose.
    planted: Option<Transform>,
    /// What is left in it of others that it came from by motion matching.
    fading: Vec<Fading>,
}

/// Where a clip's root is, as the entity sees it.
struct Root<'a> {
    clip: &'a Clip,
    /// Of what is above it.
    above: Affine3A,
    rest: Transform,
}

impl Root<'_> {
    fn at(&self, over: f64) -> Affine3A {
        self.place((over * f64::from(self.clip.about.seconds)) as f32)
    }

    fn place(&self, seconds: f32) -> Affine3A {
        let mut place = self.rest;
        let tracks = self.clip.root_tracks.iter();
        let tracks = tracks.map(|index| &self.clip.tracks[*index]);
        for track in tracks {
            let value = track.at(seconds);
            put(&mut place, track.property, &value);
        }
        self.above * place.compute_affine()
    }

    /// Where the entity is, seen from where it was at the beginning, if it goes the root's way over the ground.
    fn way(&self, over: f64) -> Isometry3d {
        let (first, now) = (self.at(0.0), self.at(over));
        let rotation = |place: Affine3A| place.to_scale_rotation_translation().1;
        let turned = rotation(now) * rotation(first).inverse();
        let flat = |place: Affine3A| Vec3::from(place.translation).with_y(0.0);
        let turn = Quat::from_rotation_y(2.0 * turned.y.atan2(turned.w));
        Isometry3d::new(flat(now) - turn * flat(first), turn)
    }

    /// Where the bone is without its way, as the one above it sees it.
    fn planted(&self, over: f64) -> Transform {
        let place = Affine3A::from(self.way(over)).inverse() * self.at(over);
        Transform::from_matrix((self.above.inverse() * place).into())
    }
}

/// An `Animation` as a graph: a state for each name that still plays, and a way to the one that is to.
fn graph_of(animation: &Animation, now: &AnimationState) -> Graph {
    let playing = now.layers.iter().flat_map(|layer| &layer.playing);
    let names: BTreeSet<&String> = (playing.map(|playing| &playing.state))
        .filter(|name| **name != animation.name)
        .collect();
    let state = |name: &String| State {
        name: name.clone(),
        actions: (!name.is_empty())
            .then(|| Point {
                action: name.clone(),
                at: Vec::new(),
            })
            .into_iter()
            .collect(),
        speed: animation.speed,
        looped: animation.looped,
        root_motion: animation.root_motion,
        ..default()
    };
    Graph {
        layers: vec![Layer {
            states: [&animation.name]
                .into_iter()
                .chain(names)
                .map(state)
                .collect(),
            transitions: vec![Transition {
                to: animation.name.clone(),
                fade: animation.fade,
                ..default()
            }],
            ..default()
        }],
        ..default()
    }
}

/// A model that plays, in this tick.
struct Job {
    id: Id,
    entity: Entity,
    rig: Rig,
    /// Nothing if its graph is broken, which `refresh` tells.
    done: Option<Done>,
}

/// What a tick makes of one. It is worked out beside the others, and done to the world after that.
struct Done {
    state: AnimationState,
    graph: Arc<Graph>,
    /// The events that passed, each with its action.
    heard: Vec<(String, String)>,
    /// Actions that the model does not have.
    missing: Vec<String>,
    /// Those that move the mesh away from a Character that walks by itself.
    astray: Vec<String>,
    /// How its root motion moves and turns the entity.
    moves: Option<(Vec3, f32)>,
}

/// Puts the nodes of every model that plays into its pose of this tick.
pub fn play(world: &mut World) {
    // For those that came in this tick.
    matching::prepare(world);
    let mut playing =
        world.query_filtered::<(&SceneId, Entity), Or<(With<Animation>, With<AnimationGraph>)>>();
    let mut playing: Vec<(Id, Entity)> = (playing.iter(world))
        .map(|(id, entity)| (id.0, entity))
        .collect();
    playing.sort_unstable();
    let mut playing = playing.as_slice();
    while !playing.is_empty() {
        let (now, later) = playing.split_at(apart(world, playing));
        play_together(world, now);
        playing = later;
    }
}

/// How many of these, from the first, have nothing to do with each other. One that is below another, such as a model in a
/// hand, goes with it and comes after it.
fn apart(world: &World, playing: &[(Id, Entity)]) -> usize {
    let mut before = HashSet::new();
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let first = playing.iter().position(|(_, entity)| {
        let mut line = std::iter::successors(above(entity), above);
        let is_below = line.any(|above| before.contains(&above));
        before.insert(*entity);
        is_below
    });
    first.unwrap_or(playing.len())
}

/// Does the work of these on all threads, and waits for it.
pub fn share<T: Send>(jobs: &mut [T], work: impl Fn(&mut T) + Sync) {
    let tasks = ComputeTaskPool::get();
    let share = jobs.len().div_ceil(tasks.thread_num().max(1)).max(1);
    let work = &work;
    tasks.scope(|scope| {
        for jobs in jobs.chunks_mut(share) {
            scope.spawn(async move { jobs.iter_mut().for_each(work) });
        }
    });
}

fn play_together(world: &mut World, playing: &[(Id, Entity)]) {
    let mut jobs = Vec::new();
    for (id, entity) in playing.iter().copied() {
        let nodes = model::live_nodes(world, id, entity);
        let mut rig = world.entity_mut(entity).take::<Rig>().unwrap_or_default();
        rig.follow(nodes);
        jobs.push(Job {
            id,
            entity,
            rig,
            done: None,
        });
    }
    let seen = &*world;
    share(&mut jobs, |job| job.work(seen));
    let mut places = world.query::<&mut Transform>();
    for job in jobs {
        job.finish(world, &mut places);
    }
}

impl Job {
    fn work(&mut self, world: &World) {
        let entity = world.entity(self.entity);
        let given = entity.get::<AnimationGraph>();
        let state = entity.get::<AnimationState>().cloned().unwrap_or_default();
        let graph = match entity.get::<Animation>() {
            Some(animation) => Arc::new(graph_of(animation, &state)),
            // `refresh` tells what is wrong with it.
            None => match given.map(|given| data_file::get::<Graph>(world, &given.file)) {
                Some(Ok(graph)) => graph,
                _ => return,
            },
        };
        let mut values = graph.values(given.map(|given| &given.parameters));
        let walker = character::above(world, self.entity);
        if let Some(stance) = walker.and_then(|walker| world.get(walker)) {
            let measured = graph.character.iter();
            values.extend(measured.map(|(name, what)| (name.clone(), what.of(stance))));
        }
        let file = instance::file_at(world, self.entity).unwrap_or_default();
        let mut done = Done {
            state,
            graph: graph.clone(),
            heard: Vec::new(),
            missing: Vec::new(),
            astray: Vec::new(),
            moves: None,
        };
        let mut shifts = std::mem::take(&mut self.rig.shifts);
        let nodes = self.rig.nodes();
        let casts = advance(
            world,
            self.entity,
            nodes,
            &file,
            &values,
            &mut shifts,
            &mut done,
        );
        self.rig.shifts = shifts;
        let layers = graph.layers.iter().zip(&casts);
        let layers = layers.map(|(layer, casts)| (&layer.bones[..], &casts[..]));
        self.rig.mix(world, layers);
        self.done = Some(done);
    }

    fn finish(self, world: &mut World, places: &mut QueryState<&mut Transform>) {
        let Self {
            id,
            entity,
            mut rig,
            done,
        } = self;
        let Some(done) = done else {
            world.entity_mut(entity).insert(rig);
            return;
        };
        for action in done.missing {
            error!("the model of entity {} has no animation {action:?}", id.0);
        }
        for action in done.astray {
            error!(
                "the animation {action:?} of entity {} gets on by itself, and so does the Character that it is on: the body runs ahead and jumps back each time it begins again. Give its state \"root_motion\": \"Told\", or \"Entity\" for the animation to walk the Character",
                id.0
            );
        }
        if let Some((way, turn)) = done.moves {
            go(world, entity, &done.state, way, turn);
        }
        for (event, action) in done.heard {
            let told = signal::emit(world, id, &event, |_| json!({ "action": action }));
            told.expect("it is in the scene");
        }
        let once = &done.graph.once;
        if !once.is_empty()
            && let Some(mut given) = world.get_mut::<AnimationGraph>(entity)
        {
            given.parameters.retain(|name, _| !once.contains(name));
        }
        rig.show(world, entity, places);
        world.entity_mut(entity).insert((done.state, rig));
    }
}

/// The clips that a state plays with how much there is of each, those that the model has.
fn clips(
    world: &World,
    file: &str,
    state: &State,
    playing: &Playing,
    values: &BTreeMap<String, f32>,
) -> Vec<(Arc<Clip>, f32)> {
    if let (Some(matching), Some(matched)) = (&state.matching, &playing.matched) {
        let database = matching::find(world, file, matching);
        let clip = database.and_then(|database| database.clip(&matched.now).cloned());
        return clip.into_iter().map(|clip| (clip, 1.0)).collect();
    }
    let templates = world.resource::<Templates>();
    let weights = state.actions.iter().zip(state.weights(values));
    let found = weights
        .filter(|(_, weight)| *weight > 0.0)
        .filter_map(|(point, weight)| {
            let mut clips = templates.clips(file)?.iter();
            let clip = clips.find(|clip| clip.about.name == point.action)?;
            Some((clip.clone(), weight))
        });
    found.collect()
}

/// The events of a clip between two parts of the way, with how often it began again in between.
fn passed(
    clip: &Clip,
    from: f64,
    after: f64,
    rounds: u32,
) -> impl Iterator<Item = (String, String)> {
    let passed = clip.events.iter().filter(move |event| {
        let at = event.seconds / f64::from(clip.about.seconds);
        let first = at >= from && (at < after || rounds > 0 || after == 1.0 && from < 1.0);
        first || rounds > 0 && at < after || rounds > 1
    });
    passed.map(|event| (event.name.clone(), clip.about.name.clone()))
}

/// Goes on by one tick: moves what plays along its way, and the entity with it, and then takes the transitions. Gives what
/// each layer shows now.
fn advance(
    world: &World,
    entity: Entity,
    nodes: &BTreeMap<Id, Found>,
    file: &str,
    values: &BTreeMap<String, f32>,
    shifts: &mut Shifts,
    done: &mut Done,
) -> Vec<Vec<Cast>> {
    /// Of a single pose, so that it ends too.
    const SHORTEST: f32 = 1.0 / 60.0;
    /// Of a state without actions.
    const EMPTY: f32 = 1.0;
    let step = world.resource::<Time>().delta_secs_f64();
    let Done {
        state: now,
        graph,
        heard,
        missing: unknown,
        astray,
        moves: goes,
    } = done;
    now.layers
        .resize_with(graph.layers.len(), LayerState::default);
    let mut casts = Vec::new();
    let mut way = Vec3::ZERO;
    let mut turn = 0.0;
    let mut moves = false;
    for (layer, LayerState { name, playing }) in graph.layers.iter().zip(&mut now.layers) {
        name.clone_from(&layer.name);
        // A newer version of the graph may have lost some.
        playing.retain(|playing| layer.state(&playing.state).is_some());
        let of = |playing: &Playing| layer.state(&playing.state).expect("kept above");
        if let Some(first) = playing.first_mut() {
            let state = of(first);
            first.follow(state);
        }
        let shown = |playing: &[Playing]| -> Vec<Vec<(Arc<Clip>, f32)>> {
            // How much is left for those further back.
            let mut left = 1.0;
            let count = playing.len();
            let each = playing.iter().enumerate().map(|(index, playing)| {
                let cover = if index + 1 == count {
                    1.0
                } else {
                    playing.cover()
                };
                let much = left * cover;
                left -= much;
                let mut clips = clips(world, file, of(playing), playing, values);
                clips.iter_mut().for_each(|(_, weight)| *weight *= much);
                clips
            });
            each.collect()
        };

        for playing in &mut *playing {
            playing.since += step as f32;
        }
        let clips_now = shown(playing);
        let mut rates: Vec<f64> = (playing.iter())
            .map(|playing| {
                let clips = clips(world, file, of(playing), playing, values);
                let long = clips
                    .iter()
                    .map(|(clip, weight)| clip.about.seconds * weight);
                let long = long.reduce(|sum, more| sum + more).unwrap_or(EMPTY);
                f64::from(playing.speed / f32::max(long, SHORTEST))
            })
            .collect();
        for index in (1..playing.len())
            .rev()
            .filter(|index| playing[index - 1].in_step)
        {
            let cover = f64::from(playing[index - 1].cover());
            rates[index - 1] = rates[index].lerp(rates[index - 1], cover);
        }
        for index in (1..playing.len()).filter(|index| playing[index - 1].in_step) {
            rates[index] = rates[index - 1];
        }
        // What matching moves goes on in full while it comes in, as nothing else steers the character then. One that fades
        // out leaves that to what comes, or gives its part to root motion.
        let newest = playing.first().map(|first| first.root_motion);
        for (index, playing) in playing.iter_mut().enumerate() {
            if let Some(matching) = &of(playing).matching {
                let Some(database) = matching::find(world, file, matching) else {
                    continue;
                };
                let body = Body::of(world, entity);
                let went = (playing.matched.as_mut()).and_then(|matched| {
                    matched.go_on(matching, &database, shifts, &body, index == 0)
                });
                let Some(went) = went else {
                    playing.matched = Some(Matched::begin(matching, &database, &body));
                    continue;
                };
                let part = match newest {
                    _ if index == 0 => 1.0,
                    Some(RootMotion::Entity) => {
                        clips_now[index].iter().map(|(_, weight)| weight).sum()
                    }
                    _ => 0.0,
                };
                if part > 0.0 && went.moves {
                    moves = true;
                    way += part * went.way;
                    turn += part * went.turn;
                }
                if index == 0
                    && let [(clip, _)] = &clips_now[0][..]
                {
                    heard.extend(passed(clip, went.from, went.after, went.rounds));
                }
                continue;
            }
            let (from, to) = (playing.over, playing.over + step * rates[index]);
            playing.over = if playing.looped {
                to.fract()
            } else {
                to.min(1.0)
            };
            let rounds = if playing.looped { to as u32 } else { 0 };
            if index == 0
                && let Some((clip, _)) =
                    (clips_now[0].iter()).max_by(|(_, one), (_, two)| one.total_cmp(two))
            {
                heard.extend(passed(clip, from, playing.over, rounds));
            }
            if playing.root_motion == RootMotion::Mesh {
                continue;
            }
            moves |= playing.root_motion == RootMotion::Entity;
            for (clip, weight) in &clips_now[index] {
                let Some(root) = root(world, entity, nodes, clip) else {
                    continue;
                };
                let whole = (0..rounds).fold(Isometry3d::IDENTITY, |all, _| all * root.way(1.0));
                let made = root.way(from).inverse() * whole * root.way(playing.over);
                way += *weight * Vec3::from(made.translation);
                let angle = 2.0 * made.rotation.y.atan2(made.rotation.w);
                turn += weight * ((angle + PI).rem_euclid(TAU) - PI);
            }
        }
        // What is covered whole has just been counted a last time, so that a body it moved comes to rest.
        if let Some(covering) = playing.iter().position(|playing| playing.cover() >= 1.0) {
            playing.truncate(covering + 1);
        }

        let begins = match playing.first() {
            None => Some((&layer.states[0], None)),
            Some(first) => {
                let next = layer.next(&first.state, first.over, values);
                next.map(|next| (layer.state(&next.to).expect("checked"), Some(next)))
            }
        };
        if let Some((state, transition)) = begins {
            let missing = state.names().filter(|action| {
                let clips = world
                    .resource::<Templates>()
                    .clips(file)
                    .unwrap_or_default();
                clips.iter().all(|clip| clip.about.name != *action)
            });
            unknown.extend(missing.map(str::to_owned));
            if state.root_motion == RootMotion::Mesh
                && state.looped
                && character::above(world, entity).is_some()
            {
                /// In metres: more than a body sways on the spot.
                const FAR: f32 = 0.3;
                let clips = world.resource::<Templates>().clips(file);
                let clips = clips.into_iter().flatten();
                let far = clips
                    .filter(|clip| state.names().any(|action| action == clip.about.name))
                    .filter(|clip| {
                        let root = root(world, entity, nodes, clip);
                        root.is_some_and(|root| root.way(1.0).translation.xz().length() > FAR)
                    });
                astray.extend(far.map(|clip| clip.about.name.clone()));
            }
            let in_step = transition.is_some_and(|transition| transition.in_step);
            let mut next = Playing {
                state: state.name.clone(),
                over: playing
                    .first()
                    .filter(|_| in_step)
                    .map_or(0.0, |first| first.over),
                fade: transition.map_or(0.0, |transition| transition.fade),
                in_step,
                ..default()
            };
            next.follow(state);
            next.matched = state.matching.as_ref().and_then(|matching| {
                let database = matching::find(world, file, matching)?;
                Some(Matched::begin(
                    matching,
                    &database,
                    &Body::of(world, entity),
                ))
            });
            playing.insert(0, next);
        }
        let shown = shown(playing);
        let mut each = Vec::new();
        for (playing, clips) in playing.iter_mut().zip(shown) {
            let matching = of(playing).matching.as_ref();
            let matched = matching.zip(playing.matched.as_ref());
            let matched = matched.and_then(|(matching, matched)| {
                let database = matching::find(world, file, matching)?;
                playing.over = matched.over(&database);
                matched.show(matching, &database, shifts)
            });
            let (fading, mut planted) = match matched {
                Some((fading, place)) => (fading, Some(place)),
                None => (Vec::new(), None),
            };
            let mut fading = Some(fading);
            each.extend(clips.into_iter().map(|(clip, weight)| {
                if playing.root_motion != RootMotion::Mesh {
                    let root = root(world, entity, nodes, &clip);
                    planted = root.map(|root| root.planted(playing.over));
                }
                Cast {
                    clip,
                    over: playing.over,
                    weight,
                    planted,
                    fading: fading.take().unwrap_or_default(),
                }
            }));
        }
        each.retain(|cast| cast.weight > 0.0);
        casts.push(each);
    }
    let step = step as f32;
    let ways = place(world, entity).affine();
    now.velocity = ways.transform_vector3(way) / step;
    now.turn = turn / step;
    *goes = moves.then_some((way, turn));
    casts
}

/// Has an entity drawn between two ticks, as bodies are.
pub fn ease(world: &mut World, entity: Entity) {
    let mut entity = world.entity_mut(entity);
    if !entity.contains::<TranslationInterpolation>() {
        entity.insert((TranslationInterpolation, RotationInterpolation));
    }
}

/// Moves an entity by the root motion of a tick.
fn go(world: &mut World, entity: Entity, now: &AnimationState, way: Vec3, turn: f32) {
    let walker = character::above(world, entity);
    if let Some(mut steer) = walker.and_then(|walker| world.get_mut::<Steer>(walker)) {
        steer.drive = Some(Drive {
            velocity: now.velocity,
            turn: now.turn,
        });
        return;
    }
    ease(world, entity);
    let mut entity = world.entity_mut(entity);
    if entity
        .get::<RigidBody>()
        .is_some_and(|body| !body.is_static())
    {
        if let Some(mut velocity) = entity.get_mut::<LinearVelocity>() {
            // Falling stays its own.
            velocity.0 = now.velocity.with_y(velocity.y);
        }
        if let Some(mut velocity) = entity.get_mut::<AngularVelocity>() {
            velocity.0.y = now.turn;
        }
        return;
    }
    let mut place = entity.get_mut::<Transform>().expect("comes with a model");
    let moved = place.transform_point(way);
    place.translation = moved;
    place.rotate_local_y(turn);
}

fn root<'a>(
    world: &World,
    entity: Entity,
    nodes: &BTreeMap<Id, Found>,
    clip: &'a Clip,
) -> Option<Root<'a>> {
    let node = clip.root?;
    let live = *nodes.get(&node)?;
    let above = live.above(world)?;
    let above = match above == Found::There(entity) {
        true => Affine3A::IDENTITY,
        false => place_below(world, above, Some(entity)).affine(),
    };
    Some(Root {
        clip,
        above,
        rest: live.transform(world)?,
    })
}
