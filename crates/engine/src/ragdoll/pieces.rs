//! What a ragdoll is made from: the bones that have a `Solid` or, in a known rig, those of a human body by a table, with
//! capsules and masses from the size of the skeleton. What the bones say themselves goes before the table.

use avian3d::prelude::Collider;
use bevy::prelude::*;
use locus_protocol::Id;

use crate::bones::{self, Found};
use crate::cameras::place;
use crate::instance::{self, Templates};
use crate::model;
use crate::shape::{self, Joint, Mass, Solid};

/// One bone that gets a body, and what hangs it on the piece above.
pub struct Piece {
    pub bone: Entity,
    pub above: Option<usize>,
    /// Its form as the bone sees it, in metres.
    pub form: Collider,
    pub mass: f32,
    /// How its joint is turned: as the piece above and as it sees it. X bends, Y goes along and Z is to the side.
    pub joint: [Quat; 2],
    /// In radians about those.
    pub min: Vec3,
    pub max: Vec3,
    /// Of the trunk, whose parts lie in each other.
    pub is_core: bool,
}

#[derive(Default)]
pub struct Body {
    /// Those above come first; the first is the hips.
    pub pieces: Vec<Piece>,
    /// Thigh, shin and foot.
    pub legs: Vec<[usize; 3]>,
}

/// The name of a bone in Rigify and in CloudRig, without the side.
type Bone = [&'static str; 2];

enum Form {
    /// From one side to the other, as far apart as this share of these two bones, and at half the height between.
    Across(Bone, f32),
    /// Along the bone, up to where this one begins, and past it by this share of the height.
    To(Bone, f32),
    /// As far along the bone as this.
    Out(f32),
    /// Flat on the ground, up to the toes.
    Sole(Bone),
}

struct Row {
    bone: Bone,
    /// There is one on each side.
    sided: bool,
    /// The row that it hangs on.
    above: usize,
    form: Form,
    /// Lengths are shares of the height from the ankles to the head's joint.
    radius: f32,
    /// A share of the whole.
    mass: f32,
    /// The way that its end goes when it bends.
    bends: Vec3,
    /// In degrees: bending, about its length, and to the side.
    min: Vec3,
    max: Vec3,
}

const FORWARD: Vec3 = Vec3::NEG_Z;

const fn row(
    bone: Bone,
    sided: bool,
    above: usize,
    form: Form,
    [radius, mass]: [f32; 2],
    bends: Vec3,
    [min, max]: [[f32; 3]; 2],
) -> Row {
    Row {
        bone,
        sided,
        above,
        form,
        radius,
        mass,
        bends,
        min: Vec3::from_array(min),
        max: Vec3::from_array(max),
    }
}

const THIGH: Bone = ["DEF-thigh", "DEF-Thigh1"];
const SHIN: Bone = ["DEF-shin", "DEF-Shin1"];
const FOOT: Bone = ["DEF-foot", "DEF-Foot"];
const ARM: Bone = ["DEF-upper_arm", "DEF-Upperarm1"];
const FOREARM: Bone = ["DEF-forearm", "DEF-Forearm1"];
const HAND: Bone = ["DEF-hand", "DEF-Hand"];
const CHEST: Bone = ["DEF-spine.003", "DEF-Spine3"];
const HEAD: usize = 3;
const LEG: [usize; 3] = [6, 7, 8];

/// A hand goes with its forearm: under a whole body, no joint would hold one so light.
#[rustfmt::skip]
const HUMAN: [Row; 9] = [
    row(["DEF-spine", "DEF-Spine1"], false, 0, Form::Across(THIGH, 0.9), [0.08, 0.15], FORWARD, [[0.0; 3], [0.0; 3]]),
    row(["DEF-spine.001", "DEF-Spine2"], false, 0, Form::To(CHEST, 0.0), [0.08, 0.12], FORWARD, [[-15.0, -20.0, -20.0], [40.0, 20.0, 20.0]]),
    row(CHEST, false, 1, Form::Across(ARM, 0.5), [0.09, 0.22], FORWARD, [[-15.0, -20.0, -20.0], [40.0, 20.0, 20.0]]),
    row(["DEF-spine.006", "DEF-Head"], false, 2, Form::Out(0.12), [0.1, 0.08], FORWARD, [[-40.0, -55.0, -30.0], [40.0, 55.0, 30.0]]),
    row(ARM, true, 2, Form::To(FOREARM, 0.0), [0.035, 0.027], FORWARD, [[-50.0, -80.0, -95.0], [130.0, 80.0, 95.0]]),
    row(FOREARM, true, 4, Form::To(HAND, 0.07), [0.03, 0.026], FORWARD, [[0.0, -70.0, -8.0], [135.0, 70.0, 8.0]]),
    row(THIGH, true, 0, Form::To(SHIN, 0.0), [0.055, 0.105], FORWARD, [[-30.0, -40.0, -45.0], [135.0, 40.0, 45.0]]),
    row(SHIN, true, 6, Form::To(FOOT, 0.0), [0.04, 0.045], Vec3::Z, [[-2.0, -5.0, -5.0], [125.0, 5.0, 5.0]]),
    row(FOOT, true, 7, Form::Sole(["DEF-toe", "DEF-Toe"]), [0.026, 0.016], Vec3::Y, [[-45.0, -15.0, -20.0], [45.0, 15.0, 20.0]]),
];

/// Which of the two rigs a model has, by the names of its bones.
pub fn rig(has: impl Fn(&str) -> bool) -> Option<usize> {
    (0..2).find(|rig| human(*rig).all(|(_, name)| has(&name)))
}

/// Every piece of the table, with its row.
fn human(rig: usize) -> impl Iterator<Item = (usize, String)> {
    let sides = |sided: bool| if sided { vec![".L", ".R"] } else { vec![""] };
    HUMAN.iter().enumerate().flat_map(move |(index, row)| {
        let names = sides(row.sided).into_iter();
        names.map(move |side| (index, format!("{}{side}", row.bone[rig])))
    })
}

/// Where a bone is, seen from its model as Blender has it at rest, in metres.
fn rest(world: &World, model: Entity, file: &str, bone: Found) -> Isometry3d {
    let templates = world.resource::<Templates>();
    let line = std::iter::successors(Some(bone), |bone| bone.above(world));
    let mut whole = GlobalTransform::IDENTITY;
    for bone in line.take_while(|bone| *bone != Found::There(model)) {
        let node = bone.inner(world).and_then(|inner| inner.node);
        let made = node.and_then(|node| templates.transform(file, node.key));
        whole = made.or_else(|| bone.transform(world)).unwrap_or_default() * whole;
    }
    let large = place(world, model).scale();
    Isometry3d::new(whole.translation() * large, whole.rotation())
}

/// A capsule between two points, or a ball if they are close.
fn capsule(from: Vec3, to: Vec3, radius: f32) -> Collider {
    let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0);
    match half.length() > 0.01 {
        true => Collider::capsule_endpoints(radius, from, to),
        false => Collider::compound(vec![(middle, Quat::IDENTITY, Collider::sphere(radius))]),
    }
}

/// The pieces of a model as it is in the world, or none.
pub fn body(world: &mut World, id: Id, model: Entity, mass: f32) -> Body {
    let nodes = model::nodes_of(world, id, model);
    let rig = rig(|name| nodes.contains_key(&model::key(name)));
    for (_, name) in rig.into_iter().flat_map(human) {
        bones::hold(world, nodes[&model::key(&name)]);
    }
    let world = &*world;
    let nodes = model::nodes_of(world, id, model);
    let node = |name: &str| nodes.get(&model::key(name)).copied();
    let Some(file) = instance::file_at(world, model) else {
        return Body::default();
    };
    let rest = |bone: Found| rest(world, model, &file, bone);
    let mut body = match rig {
        Some(rig) => table(rig, node, rest, mass),
        None => said(world, model, &nodes, rest),
    };
    for index in 0..body.pieces.len() {
        let piece = &body.pieces[index];
        let bone = piece.bone;
        let form = world
            .get::<Solid>(bone)
            .and_then(|_| shape::form(world, bone));
        let turn = rest(bone.into()).rotation;
        let above = piece
            .above
            .map(|above| rest(body.pieces[above].bone.into()).rotation);
        let piece = &mut body.pieces[index];
        if let Some(form) = form {
            piece.form = form;
        }
        if let Some(Mass(mass)) = world.get(bone) {
            piece.mass = *mass;
        }
        if let Some(Joint { min, max }) = world.get(bone) {
            piece.joint = [
                above.map_or(turn, |above| above.inverse() * turn),
                Quat::IDENTITY,
            ];
            (piece.min, piece.max) = (min.map(f32::to_radians), max.map(f32::to_radians));
        }
    }
    body
}

fn table(
    rig: usize,
    node: impl Fn(&str) -> Option<Found>,
    rest: impl Fn(Found) -> Isometry3d,
    mass: f32,
) -> Body {
    let found: Vec<(usize, String)> = human(rig).collect();
    let at = |name: &str| node(name).map(&rest);
    let joint = |row: usize| at(&found.iter().find(|(of, _)| *of == row).expect("in it").1);
    let (Some(head), Some(foot)) = (joint(HEAD), joint(LEG[2])) else {
        return Body::default();
    };
    let tall = head.translation.y - foot.translation.y;
    let mut body = Body::default();
    for (index, name) in &found {
        let row = &HUMAN[*index];
        let side = if row.sided {
            &name[name.len() - 2..]
        } else {
            ""
        };
        let of = |bone: Bone, side: &str| at(&format!("{}{side}", bone[rig]));
        let bone = node(name).expect("the rig has it");
        let here = rest(bone);
        let start = Vec3::from(here.translation);
        let radius = row.radius * tall;
        let along = here.rotation * Vec3::Y;
        let point = |bone: Bone, side: &str| of(bone, side).map(|at| Vec3::from(at.translation));
        let (from, to) = match row.form {
            Form::Across(bones, share) => {
                let ends = [".L", ".R"].map(|side| point(bones, side).unwrap_or(start));
                let middle = (ends[0] + ends[1]) / 2.0;
                let level = middle.with_y((middle.y + start.y) / 2.0);
                (
                    level + (ends[0] - middle) * share,
                    level + (ends[1] - middle) * share,
                )
            }
            Form::To(end, past) => {
                let end = point(end, side)
                    .or(point(end, ""))
                    .unwrap_or(start + along * radius);
                let inside = (end - start).clamp_length_max(radius / 2.0);
                (
                    start + inside,
                    end - inside + inside.normalize_or_zero() * past * tall,
                )
            }
            Form::Out(length) => {
                let end = start + along * length * tall;
                (start + along * radius.min(length * tall / 2.0), end)
            }
            Form::Sole(toes) => {
                let toes = point(toes, side).unwrap_or(start + FORWARD * 0.08 * tall);
                let ahead = (toes - start).with_y(0.0);
                // A little above the ground: a shoe bends when it rolls off, and this doesn't.
                let level = radius + 0.01 * tall;
                let heel = (start - ahead * 0.2).with_y(level);
                (heel, (start + ahead * 1.4).with_y(level))
            }
        };
        let along = match row.form {
            Form::To(..) | Form::Sole(_) => (to - from).normalize_or(along),
            Form::Across(..) | Form::Out(_) => along,
        };
        let side_way = row
            .bends
            .reject_from(along)
            .normalize_or(along.any_orthonormal_vector());
        // It bends about X, which brings Y to Z.
        let turn = Quat::from_mat3(&Mat3::from_cols(along.cross(side_way), along, side_way));
        let above = (*index > 0).then(|| {
            // The first of that row, or the one on the same side.
            let is_above = |(of, name): &(usize, String)| {
                *of == row.above && (!HUMAN[*of].sided || name.ends_with(side))
            };
            found
                .iter()
                .position(is_above)
                .expect("rows above come first")
        });
        let turned = above.map_or(here, |above: usize| rest(body.pieces[above].bone.into()));
        let inner = here.inverse();
        body.pieces.push(Piece {
            bone: bone.whole().expect("held by `body`"),
            above,
            form: capsule(inner * from, inner * to, radius),
            mass: row.mass * mass,
            joint: [turned.rotation, here.rotation].map(|own| own.inverse() * turn),
            min: row.min.map(f32::to_radians),
            max: row.max.map(f32::to_radians),
            is_core: !row.sided,
        });
    }
    let of = |row: usize| {
        let rows = found.iter().enumerate();
        rows.filter(move |(_, (of, _))| *of == row)
            .map(|(index, _)| index)
    };
    let legs = of(LEG[0]).zip(of(LEG[1])).zip(of(LEG[2]));
    body.legs = legs
        .map(|((thigh, shin), foot)| [thigh, shin, foot])
        .collect();
    body
}

/// Those of a rig that no table knows: every bone with a `Solid`.
fn said(
    world: &World,
    model: Entity,
    nodes: &std::collections::BTreeMap<Id, Found>,
    rest: impl Fn(Found) -> Isometry3d,
) -> Body {
    /// Of a body, in kilograms a cubic metre.
    const DENSITY: f32 = 1000.0;
    let above = |entity: Entity| {
        let line = std::iter::successors(Some(entity), |entity| {
            world.get::<ChildOf>(*entity).map(ChildOf::parent)
        });
        line.skip(1).take_while(move |entity| *entity != model)
    };
    let mut solid: Vec<(usize, Id, Entity)> = (nodes.iter())
        .filter_map(|(id, bone)| Some((*id, bone.whole()?)))
        .filter(|(_, bone)| world.get::<Solid>(*bone).is_some())
        .map(|(id, bone)| (above(bone).count(), id, bone))
        .collect();
    solid.sort_unstable();
    let mut pieces: Vec<Piece> = Vec::new();
    for (_, _, bone) in solid {
        let Some(form) = shape::form(world, bone) else {
            continue;
        };
        let on =
            above(bone).find_map(|entity| pieces.iter().position(|piece| piece.bone == entity));
        // Only one can be the first; what hangs on nothing hangs on it.
        let on = on.or((!pieces.is_empty()).then_some(0));
        let turn = rest(bone.into()).rotation;
        let turned = on.map_or(turn, |on| rest(pieces[on].bone.into()).rotation);
        pieces.push(Piece {
            bone,
            above: on,
            mass: form.shape().mass_properties(DENSITY).mass(),
            form,
            joint: [turned.inverse() * turn, Quat::IDENTITY],
            min: Vec3::splat(-std::f32::consts::PI),
            max: Vec3::splat(std::f32::consts::PI),
            is_core: false,
        });
    }
    Body {
        pieces,
        legs: Vec::new(),
    }
}
