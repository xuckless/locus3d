//! Posing a model by hand while the scene is being edited: a limb that reaches for a place, poses as files, and the joints
//! in the view that a person drags. What it changes are the nodes' own Transforms, so a pose is an edit like any other.

use std::collections::BTreeMap;
use std::{fs, io};

use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use locus_protocol::{CommandError, Id, Place, PoseFrom, Tool};
use serde::{Deserialize, Serialize};

use super::{Clip, put};
use crate::cameras::{self, HELP, eye_in_use, place};
use crate::data_file::is_path;
use crate::edit::{self, Gesture};
use crate::execute::Using;
use crate::ids::{Ids, owner};
use crate::instance::{self, Inner, Templates};
use crate::look::{self, Selection};
use crate::script::Project;
use crate::{feet, model, scene};

const ENDING: &str = ".pose.json";

/// The nodes that are elsewhere than their model's file has them, by name.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pose {
    nodes: BTreeMap<String, Place>,
}

/// A node of a model that can be posed: all but the one that stands for the file.
struct Joint {
    entity: Entity,
    name: String,
    above: Option<Id>,
    /// Where its file has it.
    rest: Transform,
}

/// A model, or a part of it from one node down.
struct Figure {
    /// All of the model, by their ids in its file.
    joints: BTreeMap<Id, Joint>,
    file: String,
    /// None: the whole.
    from: Option<Id>,
}

impl Figure {
    fn of(world: &World, id: Id) -> Result<Self, CommandError> {
        let known = world.resource::<Ids>();
        let entity = known.get(id).ok_or(CommandError::NoEntity(id))?;
        let node = world.get::<Inner>(entity).and_then(|inner| inner.node);
        let node = node.and_then(|node| Some((node.model?, node.key)));
        let (model, from) = match node {
            Some((model, key)) => (model, Some(key).filter(|key| *key != model::ROOT)),
            None => (id, None),
        };
        let entity = known.get(model).ok_or(CommandError::NoEntity(model))?;
        world
            .get::<model::Model>(entity)
            .ok_or_else(|| CommandError::NoComponent("Model".into()))?;
        let file = instance::file_at(world, entity).unwrap_or_default();
        let templates = world.resource::<Templates>();
        let nodes = model::nodes_of(world, model, entity);
        let of = |(key, entity): (&Id, &Entity)| {
            let above = world.get::<ChildOf>(*entity)?.parent();
            let above = world.get::<Inner>(above).and_then(|inner| inner.node);
            let joint = Joint {
                entity: *entity,
                name: world.get::<Name>(*entity)?.to_string(),
                above: above.map(|node| node.key).filter(|key| *key != model::ROOT),
                rest: templates.transform(&file, *key)?,
            };
            Some((*key, joint))
        };
        let nodes = nodes.iter().filter(|(key, _)| **key != model::ROOT);
        Ok(Self {
            joints: nodes.filter_map(of).collect(),
            file,
            from,
        })
    }

    /// From a node up to the topmost.
    fn line(&self, key: Id) -> impl Iterator<Item = &Joint> {
        let joint = |key: Id| self.joints.get(&key);
        std::iter::successors(joint(key), move |below| joint(below.above?))
    }

    /// Those that a pose is for.
    fn meant(&self) -> impl Iterator<Item = (&Id, &Joint)> {
        let from = self.from.and_then(|from| self.joints.get(&from));
        let is_below = move |key: &Id| {
            from.is_none_or(|from| self.line(*key).any(|above| above.entity == from.entity))
        };
        self.joints.iter().filter(move |(key, _)| is_below(key))
    }

    /// How a node is turned in the model, with the others as `places` has them.
    fn turned(&self, key: Option<Id>, places: impl Fn(&Joint) -> Transform) -> Quat {
        let line = key.into_iter().flat_map(|key| self.line(key));
        line.fold(Quat::IDENTITY, |turned, joint| {
            places(joint).rotation * turned
        })
    }

    /// A pose as seen in a mirror: what the left side did, the right one does. How far each node is turned from its rest
    /// is what is mirrored, so it does not matter which way the axes of a bone point.
    fn mirrored(&self, pose: &BTreeMap<Id, Transform>) -> BTreeMap<Id, Transform> {
        let rest = |joint: &Joint| joint.rest;
        let posed = |joint: &Joint| pose[&model::key(&joint.name)];
        let mut turned = BTreeMap::new();
        for (key, joint) in &self.joints {
            let other = model::key(&other_side(&joint.name));
            let from = if self.joints.contains_key(&other) {
                other
            } else {
                *key
            };
            let turn = self.turned(Some(from), posed) * self.turned(Some(from), rest).inverse();
            let turn = quat(turn.x, -turn.y, -turn.z, turn.w);
            turned.insert(*key, (from, turn * self.turned(Some(*key), rest)));
        }
        let place = |(key, joint): (&Id, &Joint)| {
            let (from, whole) = turned[key];
            let above = joint.above.map_or(Quat::IDENTITY, |above| turned[&above].1);
            let source = &self.joints[&from];
            let moved = pose[&from].translation - source.rest.translation;
            let moved = self.turned(source.above, rest) * moved;
            let moved = self.turned(joint.above, rest).inverse() * (moved * vec3(-1.0, 1.0, 1.0));
            let place = Transform {
                translation: joint.rest.translation + moved,
                rotation: (above.inverse() * whole).normalize(),
                scale: pose[&from].scale,
            };
            (*key, place)
        };
        self.joints.iter().map(place).collect()
    }
}

/// The name that a bone on the other side has: "DEF-hand.L" and "DEF-hand.R", "LeftArm" and "RightArm".
fn other_side(name: &str) -> String {
    const SIDES: [(&str, &str); 4] = [("L", "R"), ("l", "r"), ("Left", "Right"), ("left", "right")];
    let swapped = |word: &str| {
        for (left, right) in SIDES {
            for (from, to) in [(left, right), (right, left)] {
                // A single letter only by itself.
                match word.strip_prefix(from) {
                    Some("") => return to.to_owned(),
                    Some(rest) if from.len() > 1 => return format!("{to}{rest}"),
                    _ => {}
                }
            }
        }
        word.to_owned()
    };
    let mut other = String::new();
    for part in name.split_inclusive(|letter: char| !letter.is_alphanumeric()) {
        let word = part.trim_end_matches(|letter: char| !letter.is_alphanumeric());
        other += &swapped(word);
        other += &part[word.len()..];
    }
    other
}

pub fn save(world: &World, id: Id, file: &str) -> Result<(), CommandError> {
    let figure = Figure::of(world, id)?;
    let path = path(world, file)?;
    let mut pose = Pose::default();
    for (_, joint) in figure.meant() {
        let now = *world.get::<Transform>(joint.entity).unwrap_or(&joint.rest);
        if now != joint.rest {
            let place = Place {
                translation: now.translation.into(),
                rotation: now.rotation.into(),
                scale: now.scale.into(),
            };
            pose.nodes.insert(joint.name.clone(), place);
        }
    }
    let text = serde_json::to_string_pretty(&pose).expect("plain data") + "\n";
    let made = path.parent().map_or(Ok(()), fs::create_dir_all);
    made.and_then(|()| scene::write_whole(&path, text))
        .map_err(|error| scene::file_error(&path, error))
}

fn path(world: &World, file: &str) -> Result<std::path::PathBuf, CommandError> {
    if file.is_empty() || !is_path(file, ENDING) {
        return Err(CommandError::BadValue(format!(
            "a pose is a file inside the project, such as \"poses/wave{ENDING}\""
        )));
    }
    Ok(world.resource::<Project>().0.join(file))
}

/// What a file says that the nodes are like, over where the model has them.
fn read(
    world: &World,
    figure: &Figure,
    file: &str,
) -> Result<BTreeMap<Id, Transform>, CommandError> {
    let path = path(world, file)?;
    let text = fs::read_to_string(&path);
    let pose = text.and_then(|text| {
        serde_json::from_str::<Pose>(&text).map_err(|error| io::Error::other(error.to_string()))
    });
    let pose = pose.map_err(|error| scene::file_error(&path, error))?;
    let mut places = BTreeMap::new();
    for (name, place) in pose.nodes {
        let whole = Transform {
            translation: place.translation.into(),
            rotation: Quat::from_array(place.rotation).normalize(),
            scale: place.scale.into(),
        };
        if !whole.is_finite() {
            return Err(scene::file_error(&path, format!("{name:?} has no place")));
        }
        places.insert(model::key(&name), whole);
    }
    // One of another rig altogether.
    if !places.is_empty() && !places.keys().any(|key| figure.joints.contains_key(key)) {
        return Err(scene::file_error(
            &path,
            format!("{} has none of its nodes", figure.file),
        ));
    }
    Ok(places)
}

/// Gives the nodes that are meant the places of a pose, or a part of the way there.
pub fn take(
    world: &mut World,
    id: Id,
    from: &PoseFrom,
    mirrored: bool,
    amount: f32,
    gesture: Option<Gesture>,
) -> Result<(), CommandError> {
    if !(0.0..=1.0).contains(&amount) {
        return Err(CommandError::BadValue("`amount` is from 0 to 1".into()));
    }
    let figure = Figure::of(world, id)?;
    let rest = figure.joints.iter().map(|(key, joint)| (*key, joint.rest));
    let mut pose: BTreeMap<Id, Transform> = rest.collect();
    match from {
        PoseFrom::Rest => {}
        PoseFrom::File(file) => {
            let places = read(world, &figure, file)?;
            let known = places
                .into_iter()
                .filter(|(key, _)| figure.joints.contains_key(key));
            pose.extend(known);
        }
        PoseFrom::Animation { name, seconds } => {
            let clip = clip(world, &figure.file, name)?;
            for track in &clip.tracks {
                if let Some(place) = pose.get_mut(&track.node) {
                    put(place, track.property, &track.at(*seconds));
                }
            }
        }
    }
    if mirrored {
        pose = figure.mirrored(&pose);
    }
    let meant: Vec<(Entity, Transform)> = (figure.meant())
        .map(|(key, joint)| (joint.entity, pose[key]))
        .collect();
    let ids: Vec<Id> = meant
        .iter()
        .filter_map(|(node, _)| owner(world, *node))
        .collect();
    edit::by_hand(world, &ids, gesture, |world| {
        for (node, to) in meant {
            if let Some(mut now) = world.get_mut::<Transform>(node) {
                let to = match amount == 1.0 {
                    true => to,
                    false => Transform {
                        translation: now.translation.lerp(to.translation, amount),
                        rotation: now.rotation.slerp(to.rotation, amount).normalize(),
                        scale: now.scale.lerp(to.scale, amount),
                    },
                };
                now.set_if_neq(to);
            }
        }
    });
    Ok(())
}

fn clip(world: &World, file: &str, name: &str) -> Result<std::sync::Arc<Clip>, CommandError> {
    let clips = world
        .resource::<Templates>()
        .clips(file)
        .unwrap_or_default();
    let names = clips.iter().map(|clip| clip.about.name.as_str());
    crate::graph::known("animation", name, names).map_err(CommandError::BadValue)?;
    let mut clips = clips.iter();
    let clip = clips.find(|clip| clip.about.name == name);
    Ok(clip.expect("just looked for").clone())
}

/// The bone's name without what tells its pieces apart. Rigs cut an arm into several bones that only twist.
fn stem(name: &str) -> String {
    let parts = name.split('.');
    let parts = parts.map(|part| part.trim_end_matches(|letter: char| letter.is_ascii_digit()));
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    parts.join(".")
}

/// The two bones above an end of a limb that bend for it, as the thigh and the shin do for the foot, and the end.
fn limb(figure: &Figure, key: Id) -> Option<[&Joint; 3]> {
    let end = figure.joints.get(&key)?;
    let mut stems = vec![stem(&end.name)];
    let mut bends: Vec<&Joint> = Vec::new();
    for joint in figure.line(key).skip(1) {
        let stem = stem(&joint.name);
        if Some(&stem) == stems.last() {
            // The topmost piece turns the others along.
            if let Some(last) = bends.last_mut() {
                *last = joint;
            }
            continue;
        }
        if bends.len() == 2 {
            break;
        }
        stems.push(stem);
        bends.push(joint);
    }
    let [lower, upper] = bends[..] else {
        return None;
    };
    Some([upper, lower, end])
}

/// Which way a limb bends that is nearly straight: as in its file, seen from its upper bone.
fn hint(world: &World, figure: &Figure, [upper, lower, end]: [&Joint; 3]) -> Vec3 {
    let below = |joint: &Joint| {
        let line = figure.line(model::key(&joint.name));
        let line = line.take_while(|above| above.entity != upper.entity);
        line.fold(Vec3::ZERO, |at, joint| joint.rest.transform_point(at))
    };
    let (knee, end) = (below(lower), below(end));
    let side = knee.reject_from(end);
    // One that is straight there too: ahead, as a knee does.
    let side = match side.length() > 0.001 * knee.length() {
        true => side,
        false => return Vec3::NEG_Z,
    };
    place(world, upper.entity).rotation() * side
}

/// Has a limb of two bones bend until its end is at a place, or as near as it is long. Says how far it is from there.
pub fn reach(
    world: &mut World,
    id: Id,
    to: Vec3,
    gesture: Option<Gesture>,
) -> Result<f32, CommandError> {
    let figure = Figure::of(world, id)?;
    let limb = figure.from.and_then(|key| limb(&figure, key));
    let limb = limb.ok_or_else(|| {
        CommandError::BadValue(
            "only a bone with two others above it can reach, such as a hand or a foot; turn this one by its Transform"
                .into(),
        )
    })?;
    let hint = hint(world, &figure, limb);
    let limb = limb.map(|joint| joint.entity);
    let end = limb[2];
    let turned = place(world, end).rotation();
    let ids = limb.map(|bone| owner(world, bone).expect("nodes have ids"));
    edit::by_hand(world, &ids, gesture, |world| {
        feet::bend(world, limb, to, turned, hint);
    });
    Ok(place(world, end).translation().distance(to))
}

/// Of the gestures of the hand here. The brush has the number after it.
const CLIENT: u64 = u64::MAX - 1;
/// How near to a joint a press takes it, and how near to each other two are shown, in pixels.
const NEAR: f32 = 12.0;
/// A press that moves further than this, in pixels, is a drag.
const SLOP: f32 = 4.0;

/// A joint that a person holds.
#[derive(Clone, Copy)]
pub struct Pull {
    joint: Id,
    /// Where the pointer took it.
    from: Vec2,
    /// It moves in the plane that the Eye faces.
    plane: (Vec3, InfinitePlane3d),
    gesture: Option<Gesture>,
}

#[derive(Resource, Default)]
struct Pulls(u64);

#[derive(Default, Reflect, GizmoConfigGroup)]
struct Bones;

pub fn plugin(app: &mut App) {
    app.init_resource::<Pulls>()
        .insert_gizmo_config(
            Bones,
            GizmoConfig {
                // They are inside of the mesh.
                depth_bias: -1.0,
                render_layers: HELP,
                ..default()
            },
        )
        .add_systems(Update, shown.pipe(draw));
}

/// Where the Eye sees things, if it is what draws the view.
fn sight(world: &mut World) -> Option<look::Sight> {
    let eye = eye_in_use(world)?;
    let (pose, projection) = (*world.get(eye)?, world.get::<Projection>(eye)?.clone());
    let size = cameras::view_size(world);
    Some(look::Sight::of(pose, projection, size))
}

/// The bones of the model that is chosen, or a part of which is; of one without a skin, all nodes. Where they are too close
/// to tell apart, as those of a face or a hand from afar, only the uppermost and the chosen ones.
fn joints(world: &mut World) -> Vec<(Id, Vec3, Option<Vec3>)> {
    if world.resource::<Using>().0 != Tool::Pose {
        return Vec::new();
    }
    let Some(sight) = sight(world) else {
        return Vec::new();
    };
    let chosen = world.resource::<Selection>().0.first().copied();
    let Some(Ok(figure)) = chosen.map(|id| Figure::of(world, id)) else {
        return Vec::new();
    };
    let joints = figure.joints.values();
    let parts = joints.filter_map(|joint| world.get::<Children>(joint.entity));
    let skins = parts
        .flatten()
        .filter_map(|part| world.get::<SkinnedMesh>(*part));
    let bones: bevy::ecs::entity::EntityHashSet =
        skins.flat_map(|skin| &skin.joints).copied().collect();
    let at = |entity: Entity| place(world, entity).translation();
    let mut all: Vec<(usize, &Id, &Joint)> = (figure.joints.iter())
        .filter(|(_, joint)| bones.is_empty() || bones.contains(&joint.entity))
        .map(|(key, joint)| (figure.line(*key).count(), key, joint))
        .collect();
    all.sort_by_key(|(depth, key, _)| (*depth, **key));
    let chosen = &world.resource::<Selection>().0;
    let mut shown: Vec<Vec2> = Vec::new();
    all.into_iter()
        .filter_map(|(_, _, joint)| {
            let id = owner(world, joint.entity)?;
            let place = at(joint.entity);
            let point = sight.point(place)?;
            let is_free = shown.iter().all(|other| other.distance(point) > NEAR);
            shown.push((is_free || chosen.contains(&id)).then_some(point)?);
            let above = joint.above.map(|above| at(figure.joints[&above].entity));
            Some((id, place, above))
        })
        .collect()
}

type Shown = (Vec<(Id, Vec3, Option<Vec3>)>, Vec<Id>, Transform);

fn shown(world: &mut World) -> Shown {
    let joints = joints(world);
    let chosen = world.resource::<Selection>().0.clone();
    let eye = eye_in_use(world).and_then(|eye| world.get(eye).copied());
    (joints, chosen, eye.unwrap_or_default())
}

fn draw(In((joints, chosen, eye)): In<Shown>, mut gizmos: Gizmos<Bones>) {
    /// Of a joint's dot, as a part of how far away it is.
    const SIZE: f32 = 0.004;
    for (id, at, above) in joints {
        let color = match chosen.contains(&id) {
            true => Color::srgb(1.0, 0.75, 0.2),
            false => Color::srgb(0.45, 0.85, 1.0),
        };
        if let Some(above) = above {
            gizmos.line(above, at, color.with_alpha(0.6));
        }
        let size = at.distance(eye.translation) * SIZE;
        gizmos
            .circle(Isometry3d::new(at, eye.rotation), size, color)
            .resolution(12);
    }
}

impl Pull {
    /// Takes the joint under the pointer, which is then the one that is chosen.
    pub fn begin(world: &mut World, point: Vec2) -> Option<Self> {
        let joints = joints(world);
        let sight = sight(world)?;
        let away = |at: Vec3| Some(sight.point(at)?.distance(point));
        let near = joints
            .into_iter()
            .filter_map(|(id, at, _)| Some((id, at, away(at)?)));
        let near = near.filter(|(.., away)| *away <= NEAR);
        let (joint, at, _) = near.min_by(|a, b| a.2.total_cmp(&b.2))?;
        look::select(world, vec![joint]).ok()?;
        Some(Self {
            joint,
            from: point,
            plane: (at, InfinitePlane3d::new(sight.pose.back())),
            gesture: None,
        })
    }

    pub fn go_on(mut self, world: &mut World) -> Self {
        let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
        let window = windows.single(world).ok();
        let Some(point) = window.and_then(Window::physical_cursor_position) else {
            return self;
        };
        if self.gesture.is_none() && point.distance(self.from) > SLOP {
            let mut pulls = world.resource_mut::<Pulls>();
            pulls.0 += 1;
            self.gesture = Some(Gesture {
                client: CLIENT,
                number: pulls.0,
            });
        }
        let ray = look::view_ray(world, point).ok().flatten();
        let at = ray.and_then(|ray| {
            let distance = ray.intersect_plane(self.plane.0, self.plane.1)?;
            Some(ray.get_point(distance))
        });
        if let (Some(at), Some(_)) = (at, self.gesture) {
            // One that can't reach has its rings for turning.
            let _ = reach(world, self.joint, at, self.gesture);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_an_other_side_and_a_stem() {
        let rows = [
            ("DEF-hand.L", "DEF-hand.R", "DEF-hand.L"),
            (
                "DEF-upper_arm.R.001",
                "DEF-upper_arm.L.001",
                "DEF-upper_arm.R",
            ),
            ("DEF-Upperarm2.L", "DEF-Upperarm2.R", "DEF-Upperarm.L"),
            (
                "mixamorig:LeftForeArm",
                "mixamorig:RightForeArm",
                "mixamorig:LeftForeArm",
            ),
            ("foot_l", "foot_r", "foot_l"),
            ("Lower.Lid", "Lower.Lid", "Lower.Lid"),
        ];
        for (name, other, stem) in rows {
            assert_eq!(other_side(name), other);
            assert_eq!(other_side(other), name);
            assert_eq!(super::stem(name), stem);
        }
    }
}
