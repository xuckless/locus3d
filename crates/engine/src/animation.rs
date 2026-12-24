//! Animations: the actions in a model's file, played on its nodes, by name or by a graph (`graph`). The pose at a tick
//! follows from the files, the ticks and what `AnimationState` holds, never from what is loaded or drawn, so it is the same
//! in every run. That is why this is not Bevy's animation player, whose state is spread over its own graph and the frames.

pub mod pose;

use std::collections::{BTreeMap, BTreeSet};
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
use bevy_transform_interpolation::prelude::{RotationInterpolation, TranslationInterpolation};
use locus_protocol::{Animation as About, Components, Id};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cameras::{place, place_below};
use crate::character::{self, Drive, Steer};
use crate::data_file::{self, Files};
use crate::graph::{self, AnimationGraph, Graph, Layer, Point, State, Transition};
use crate::ids::SceneId;
use crate::instance::{self, Templates};
use crate::{execute, feet, model, ragdoll, signal};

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
    let mut bones = graph.layers.iter().flat_map(|layer| &layer.bones);
    match bones.find(|bone| !templates.has_node(&model, model::key(bone))) {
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
    tracks: Vec<Track>,
    /// What its file says happens in it.
    events: Vec<Event>,
    /// The topmost node it moves.
    root: Option<Id>,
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
        let next = self.times.partition_point(|time| *time <= seconds);
        let last = next.saturating_sub(1);
        if next == 0 || next == self.times.len() || self.form == Interpolation::Step {
            return self.key(last, 1).to_vec();
        }
        let span = self.times[next] - self.times[last];
        let part = (seconds - self.times[last]) / span;
        let (from, to) = (self.key(last, 1), self.key(next, 1));
        if self.form == Interpolation::CubicSpline {
            let (square, cube) = (part * part, part * part * part);
            let (out, into) = (self.key(last, 2), self.key(next, 0));
            return (0..self.wide)
                .map(|index| {
                    from[index] * (2.0 * cube - 3.0 * square + 1.0)
                        + out[index] * span * (cube - 2.0 * square + part)
                        + to[index] * (3.0 * square - 2.0 * cube)
                        + into[index] * span * (cube - square)
                })
                .collect();
        }
        if self.property == Property::Rotation {
            let turn = Quat::from_slice(from).slerp(Quat::from_slice(to), part);
            return turn.to_array().to_vec();
        }
        let pairs = from.iter().zip(to);
        pairs.map(|(from, to)| from.lerp(*to, part)).collect()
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
            tracks.push(Track {
                node,
                property: channel.target().property(),
                form,
                times,
                values,
                wide,
            });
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
        Ok(Arc::new(Clip {
            about,
            tracks,
            events: events.unwrap_or_default(),
            root: root.and_then(&key),
        }))
    };
    gltf.animations().map(clip).collect()
}

/// How the nodes were before, for what comes next may leave some of them alone.
#[derive(Component, Default)]
struct Rest(BTreeMap<Part, Vec<f32>>);

/// A property of a node: the node's id in the file, and the place of the property in `PROPERTIES`.
type Part = (Id, usize);

pub fn plugin(app: &mut App) {
    app.init_resource::<Files<Graph>>()
        // Before the scripts, so that they find the pose of this tick and have the last word on it.
        .add_systems(FixedPreUpdate, play)
        .add_systems(PreUpdate, data_file::refresh::<Graph>.before(execute::work))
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
    let rest = entity.take::<Rest>();
    entity.remove::<AnimationState>();
    if let (Some(Rest(rest)), Some(id)) = (rest, id) {
        entity.world_scope(|world| {
            let nodes = model::nodes_of(world, id, model);
            for (part, value) in rest {
                put(world, &nodes, part, &value);
            }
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

/// What a node has of a property; nothing if the game took it away.
fn take(world: &World, nodes: &BTreeMap<Id, Entity>, (node, property): Part) -> Option<Vec<f32>> {
    let node = world.entity(*nodes.get(&node)?);
    let place = node.get::<Transform>();
    Some(match PROPERTIES[property] {
        Property::Translation => place?.translation.to_array().to_vec(),
        Property::Rotation => place?.rotation.to_array().to_vec(),
        Property::Scale => place?.scale.to_array().to_vec(),
        Property::MorphTargetWeights => node.get::<MorphWeights>()?.weights().to_vec(),
    })
}

fn put(world: &mut World, nodes: &BTreeMap<Id, Entity>, (node, property): Part, value: &[f32]) {
    let Some(mut node) = nodes.get(&node).map(|node| world.entity_mut(*node)) else {
        return;
    };
    let property = PROPERTIES[property];
    if property == Property::MorphTargetWeights {
        if let Some(mut weights) = node.get_mut::<MorphWeights>()
            && weights.weights().len() == value.len()
        {
            weights.weights_mut().copy_from_slice(value);
        }
    } else if let Some(mut now) = node.get_mut::<Transform>() {
        let place = *now;
        now.set_if_neq(match property {
            Property::Rotation => place.with_rotation(Quat::from_slice(value).normalize()),
            Property::Scale => place.with_scale(Vec3::from_slice(value)),
            _ => place.with_translation(Vec3::from_slice(value)),
        });
    }
}

/// Adds a part of a value to a sum. A rotation has two signs; the one nearer to the sum is meant.
fn add(sum: &mut Vec<f32>, value: &[f32], much: f32, property: usize) {
    sum.resize(value.len(), 0.0);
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
    /// Its root's way over the ground is taken out of the pose.
    planted: bool,
}

/// Where a clip's root is, as the entity sees it.
struct Root<'a> {
    clip: &'a Clip,
    node: Id,
    /// Of what is above it.
    above: Affine3A,
    rest: Transform,
}

impl Root<'_> {
    fn at(&self, over: f64) -> Affine3A {
        let mut place = self.rest;
        let tracks = self
            .clip
            .tracks
            .iter()
            .filter(|track| track.node == self.node);
        for track in tracks {
            let value = track.at((over * f64::from(self.clip.about.seconds)) as f32);
            match track.property {
                Property::Translation => place.translation = Vec3::from_slice(&value),
                Property::Rotation => place.rotation = Quat::from_slice(&value).normalize(),
                Property::Scale => place.scale = Vec3::from_slice(&value),
                Property::MorphTargetWeights => {}
            }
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

/// Puts the nodes of every model that plays into its pose of this tick.
pub fn play(world: &mut World) {
    let mut playing =
        world.query_filtered::<(&SceneId, Entity), Or<(With<Animation>, With<AnimationGraph>)>>();
    let mut playing: Vec<(Id, Entity)> = (playing.iter(world))
        .map(|(id, entity)| (id.0, entity))
        .collect();
    playing.sort_unstable();
    for (id, entity) in playing {
        let given = world
            .get::<AnimationGraph>(entity)
            .cloned()
            .unwrap_or_default();
        let mut state = world
            .get::<AnimationState>(entity)
            .cloned()
            .unwrap_or_default();
        let graph = match world.get::<Animation>(entity) {
            Some(animation) => Arc::new(graph_of(animation, &state)),
            // `refresh` tells what is wrong with it.
            None => match data_file::get::<Graph>(world, &given.file) {
                Ok(graph) => graph,
                Err(_) => continue,
            },
        };
        let mut values = graph.values(&given.parameters);
        if let Some(stance) = character::above(world, entity).and_then(|walker| world.get(walker)) {
            let measured = graph.character.iter();
            values.extend(measured.map(|(name, what)| (name.clone(), what.of(stance))));
        }
        let file = instance::file_at(world, entity).unwrap_or_default();
        let nodes = model::nodes_of(world, id, entity);
        let casts = advance(
            world,
            (id, entity),
            &nodes,
            &file,
            &graph,
            &values,
            &mut state,
        );
        world.entity_mut(entity).insert(state);
        if !graph.once.is_empty()
            && let Some(mut given) = world.get_mut::<AnimationGraph>(entity)
        {
            given
                .parameters
                .retain(|name, _| !graph.once.contains(name));
        }
        pose(world, entity, &nodes, &graph, &casts);
    }
}

/// The clips of a state with how much there is of each, those that the model has.
fn clips(
    world: &World,
    file: &str,
    state: &State,
    values: &BTreeMap<String, f32>,
) -> Vec<(Arc<Clip>, f32)> {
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

/// Goes on by one tick: moves what plays along its way, and the entity with it, and then takes the transitions. Gives what
/// each layer shows now.
fn advance(
    world: &mut World,
    (id, entity): (Id, Entity),
    nodes: &BTreeMap<Id, Entity>,
    file: &str,
    graph: &Graph,
    values: &BTreeMap<String, f32>,
    now: &mut AnimationState,
) -> Vec<Vec<Cast>> {
    /// Of a single pose, so that it ends too.
    const SHORTEST: f32 = 1.0 / 60.0;
    /// Of a state without actions.
    const EMPTY: f32 = 1.0;
    let step = world.resource::<Time>().delta_secs_f64();
    now.layers
        .resize_with(graph.layers.len(), LayerState::default);
    let mut casts = Vec::new();
    let mut heard = Vec::new();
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
                let mut clips = clips(world, file, of(playing), values);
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
                let clips = clips(world, file, of(playing), values);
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
        for (index, playing) in playing.iter_mut().enumerate() {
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
                let passed = clip.events.iter().filter(|event| {
                    let at = event.seconds / f64::from(clip.about.seconds);
                    let after = playing.over;
                    let first =
                        at >= from && (at < after || rounds > 0 || after == 1.0 && from < 1.0);
                    first || rounds > 0 && at < after || rounds > 1
                });
                heard.extend(passed.map(|event| (event.name.clone(), clip.about.name.clone())));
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
            let missing = (state.actions.iter()).filter(|point| {
                let clips = world
                    .resource::<Templates>()
                    .clips(file)
                    .unwrap_or_default();
                clips.iter().all(|clip| clip.about.name != point.action)
            });
            for Point { action, .. } in missing {
                error!("the model of entity {} has no animation {action:?}", id.0);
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
            playing.insert(0, next);
        }
        let each = playing.iter().zip(shown(playing));
        let each = each.flat_map(|(playing, clips)| {
            clips.into_iter().map(|(clip, weight)| Cast {
                clip,
                over: playing.over,
                weight,
                planted: playing.root_motion != RootMotion::Mesh,
            })
        });
        casts.push(each.filter(|cast| cast.weight > 0.0).collect());
    }
    let step = step as f32;
    let ways = place(world, entity).affine();
    now.velocity = ways.transform_vector3(way) / step;
    now.turn = turn / step;
    if moves {
        go(world, entity, now, way, turn);
    }
    for (event, action) in heard {
        let told = signal::emit(world, id, &event, |_| json!({ "action": action }));
        told.expect("it is in the scene");
    }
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
    nodes: &BTreeMap<Id, Entity>,
    clip: &'a Clip,
) -> Option<Root<'a>> {
    let node = clip.root?;
    let live = *nodes.get(&node)?;
    let above = world.get::<ChildOf>(live)?.parent();
    let above = match above == entity {
        true => Affine3A::IDENTITY,
        false => place_below(world, above, Some(entity)).affine(),
    };
    Some(Root {
        clip,
        node,
        above,
        rest: *world.get(live)?,
    })
}

/// Mixes what the layers show and puts the nodes there.
fn pose(
    world: &mut World,
    entity: Entity,
    nodes: &BTreeMap<Id, Entity>,
    graph: &Graph,
    casts: &[Vec<Cast>],
) {
    let mut rest = world
        .entity_mut(entity)
        .take::<Rest>()
        .unwrap_or_default()
        .0;
    let mut posed: BTreeMap<Part, Vec<f32>> = BTreeMap::new();
    for (layer, casts) in graph.layers.iter().zip(casts) {
        let bones: BTreeSet<Entity> = (layer.bones.iter())
            .filter_map(|bone| nodes.get(&model::key(bone)).copied())
            .collect();
        let is_moved = |node: &Id| {
            let above = |node: &Entity| world.get::<ChildOf>(*node).map(ChildOf::parent);
            let node = nodes.get(node).copied();
            let mut line = std::iter::successors(node, above);
            layer.bones.is_empty() || line.any(|node| bones.contains(&node))
        };
        let mut sums: BTreeMap<Part, (Vec<f32>, f32)> = BTreeMap::new();
        for cast in casts {
            let mut values: BTreeMap<Part, Vec<f32>> = (cast.clip.tracks.iter())
                .filter(|track| is_moved(&track.node))
                .map(|track| {
                    let seconds = (cast.over * f64::from(cast.clip.about.seconds)) as f32;
                    (part(track.node, track.property), track.at(seconds))
                })
                .collect();
            if cast.planted
                && let Some(root) = root(world, entity, nodes, &cast.clip)
            {
                let place = Affine3A::from(root.way(cast.over)).inverse() * root.at(cast.over);
                let place = Transform::from_matrix((root.above.inverse() * place).into());
                let place = [
                    (Property::Translation, place.translation.to_array().to_vec()),
                    (Property::Rotation, place.rotation.to_array().to_vec()),
                ];
                values.extend(place.map(|(property, value)| (part(root.node, property), value)));
            }
            for (part, value) in values {
                let (sum, much) = sums.entry(part).or_default();
                add(sum, &value, cast.weight, part.1);
                *much += cast.weight;
            }
        }
        for (part, (mut sum, much)) in sums {
            let Some(before) = rest
                .get(&part)
                .cloned()
                .or_else(|| take(world, nodes, part))
            else {
                continue;
            };
            let below = posed.get(&part).unwrap_or(&before);
            if below.len() == sum.len() {
                add(&mut sum, below, 1.0 - much, part.1);
                posed.insert(part, sum);
            }
            rest.entry(part).or_insert(before);
        }
    }
    for (part, value) in &posed {
        put(world, nodes, *part, value);
    }
    rest.retain(|part, before| {
        let goes_on = posed.contains_key(part);
        if !goes_on {
            put(world, nodes, *part, before);
        }
        goes_on
    });
    for node in posed.keys().filter_map(|(node, _)| nodes.get(node)) {
        ease(world, *node);
    }
    world.entity_mut(entity).insert(Rest(rest));
}
