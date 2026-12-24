//! Animations: the actions in a model's file, played by name on its nodes. The pose at a tick follows from the file and the
//! ticks since the action began, never from what is loaded or drawn, so it is the same in every run.

use std::path::Path;
use std::sync::Arc;

use bevy::gltf::gltf;
use bevy::gltf::gltf::animation::util::ReadOutputs;
use bevy::gltf::gltf::animation::{Interpolation, Property};
use bevy::gltf::gltf::buffer::Source as Buffer;
use bevy::mesh::morph::MorphWeights;
use bevy::prelude::*;
use bevy_transform_interpolation::prelude::{RotationInterpolation, TranslationInterpolation};
use locus_protocol::{Animation as About, Id};

use crate::ids::SceneId;
use crate::instance::{self, Templates};
use crate::model;

/// Plays an action of the entity's `Model` while the game runs, by its name in Blender; `animations` lists them. A new name
/// starts from the beginning.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Playhead)]
pub struct Animation {
    pub name: String,
    /// 1 as it was made, 0 to hold still.
    pub speed: f32,
    /// Begins again at its end, and otherwise keeps its last pose.
    pub looped: bool,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            name: String::new(),
            speed: 1.0,
            looped: true,
        }
    }
}

pub fn check_animation(animation: &mut Animation) -> Result<(), String> {
    match animation.speed >= 0.0 {
        true => Ok(()),
        false => Err("an animation's speed is 0 or more".into()),
    }
}

/// Where an entity is in the animation it plays.
#[derive(Component, Default)]
struct Playhead {
    name: String,
    /// Those of the next pose.
    seconds: f64,
    /// How the nodes were before, for what comes next may leave some of them alone.
    before: Vec<(Entity, Transform, Vec<f32>)>,
}

/// An action as the file holds it.
pub struct Clip {
    pub about: About,
    tracks: Vec<Track>,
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
        let ends = tracks.iter().filter_map(|track| track.times.last());
        let seconds = ends.copied().fold(0.0, f32::max);
        let about = About { name, seconds };
        Ok(Arc::new(Clip { about, tracks }))
    };
    gltf.animations().map(clip).collect()
}

pub fn plugin(app: &mut App) {
    // Before the scripts, so that they find the pose of this tick and have the last word on it.
    app.add_systems(FixedPreUpdate, play).add_observer(
        |animation: On<Remove<Animation>>, mut commands: Commands| {
            let ended = |mut entity: EntityWorldMut| {
                if let Some(playhead) = entity.take::<Playhead>() {
                    entity.world_scope(|world| put_back(world, playhead));
                }
            };
            commands.entity(animation.entity).queue_silenced(ended);
        },
    );
}

fn put_back(world: &mut World, playhead: Playhead) {
    for (node, place, weights) in playhead.before {
        let Ok(mut node) = world.get_entity_mut(node) else {
            continue;
        };
        node.insert(place);
        if let Some(mut now) = node.get_mut::<MorphWeights>()
            && now.weights().len() == weights.len()
        {
            now.weights_mut().copy_from_slice(&weights);
        }
    }
}

/// Puts the nodes of every model that plays into its pose of this tick.
fn play(world: &mut World) {
    let step = world.resource::<Time>().delta_secs_f64();
    let mut playing = world.query::<(&SceneId, Entity, &Animation)>();
    let playing: Vec<(Id, Entity, Animation)> = (playing.iter(world))
        .map(|(id, entity, animation)| (id.0, entity, animation.clone()))
        .collect();
    for (
        id,
        entity,
        Animation {
            name,
            speed,
            looped,
        },
    ) in playing
    {
        let file = instance::file_at(world, entity);
        let templates = world.resource::<Templates>();
        let clip = file.and_then(|file| templates.clip(&file, &name));
        let mut playhead = world.get_mut::<Playhead>(entity).expect("comes along");
        let begins = playhead.name != name;
        if begins {
            let ended = std::mem::take(&mut *playhead);
            put_back(world, ended);
            if clip.is_none() && !name.is_empty() {
                error!("the model of entity {} has no animation {name:?}", id.0);
            }
        }
        let nodes = model::nodes_of(world, id, entity);
        let mut playhead = world.get_mut::<Playhead>(entity).expect("comes along");
        playhead.name = name;
        let Some(clip) = clip else {
            continue;
        };
        let length = f64::from(clip.about.seconds);
        let now = playhead.seconds;
        playhead.seconds = match looped && length > 0.0 {
            true => (now + step * f64::from(speed)) % length,
            false => (now + step * f64::from(speed)).min(length),
        };
        let mut before: Vec<(Entity, Transform, Vec<f32>)> = Vec::new();
        for track in &clip.tracks {
            // One that the game took away.
            let Some(node) = nodes.get(&track.node) else {
                continue;
            };
            let mut node = world.entity_mut(*node);
            let Some(place) = node.get::<Transform>().copied() else {
                continue;
            };
            if begins && before.last().is_none_or(|(last, ..)| *last != node.id()) {
                let weights = node.get::<MorphWeights>();
                let weights = weights.map_or(Vec::new(), |weights| weights.weights().to_vec());
                before.push((node.id(), place, weights));
                // Drawn between two ticks as bodies are.
                node.insert((TranslationInterpolation, RotationInterpolation));
            }
            let value = track.at(now as f32);
            let posed = match track.property {
                Property::Translation => place.with_translation(Vec3::from_slice(&value)),
                Property::Rotation => place.with_rotation(Quat::from_slice(&value).normalize()),
                Property::Scale => place.with_scale(Vec3::from_slice(&value)),
                Property::MorphTargetWeights => {
                    if let Some(mut weights) = node.get_mut::<MorphWeights>()
                        && weights.weights().len() == value.len()
                    {
                        weights.weights_mut().copy_from_slice(&value);
                    }
                    continue;
                }
            };
            if let Some(mut place) = node.get_mut::<Transform>() {
                place.set_if_neq(posed);
            }
        }
        if begins {
            // A node with several tracks apart from each other is there more than once: the first knows best.
            before.reverse();
            (world.get_mut::<Playhead>(entity).expect("comes along")).before = before;
        }
    }
}
