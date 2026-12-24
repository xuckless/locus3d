//! Feet on uneven ground: after each tick a ray looks for the ground under every foot, the hips come down as far as the lowest
//! foot has to, and the legs bend until each foot is on its ground, turned to the slope. The pose that the animation gave
//! comes back before the next one, so that nothing adds up, and `Footing` holds all that goes on from tick to tick.

use avian3d::prelude::{PhysicsSystems, RigidBody, Sensor, SpatialQuery, SpatialQueryFilter};
use bevy::ecs::system::SystemState;
use bevy::math::Affine3A;
use bevy::prelude::*;
use locus_protocol::{Components, Id};
use serde::Deserialize;

use crate::animation::{ease, place_below, play};
use crate::ids::SceneId;
use crate::instance::Templates;
use crate::{model, script};

/// Puts the feet of the entity's `Model` on the ground while the game runs. The entity's own place counts as the level
/// ground that its animations were made on. For what comes from a Rigify rig nothing needs to be said.
#[derive(Component, Reflect, Clone, Debug, Deserialize)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Feet {
    /// The bone that all legs hang on. Empty: that of Rigify, "DEF-spine".
    pub hips: String,
    /// Empty: those of Rigify, "DEF-thigh.L", "DEF-shin.L" and "DEF-foot.L", and the same on the right.
    pub legs: Vec<Leg>,
    /// How far above and below the entity a foot finds ground, in metres.
    pub reach: f32,
    /// How far a foot turns to a slope at most, in degrees.
    pub steepest: f32,
}

/// The bones of a leg by name. Others may be between them.
#[derive(Reflect, Clone, Debug, Default, Deserialize)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Leg {
    pub thigh: String,
    pub shin: String,
    pub foot: String,
}

impl Default for Feet {
    fn default() -> Self {
        Self {
            hips: String::new(),
            legs: Vec::new(),
            reach: 0.4,
            steepest: 40.0,
        }
    }
}

/// Where the feet stand. The engine puts it beside `Feet` when the game begins.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Footing(pub Vec<Foothold>);

#[derive(Reflect, Clone, Debug)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Foothold {
    /// How far the ground under this foot is above the entity's place. It follows the ground at a walking pace.
    pub height: f32,
    /// Which way that ground faces.
    pub normal: Vec3,
}

impl Default for Foothold {
    fn default() -> Self {
        Self {
            height: 0.0,
            normal: Vec3::Y,
        }
    }
}

/// How fast a foothold changes: in metres and radians a second. A foot that comes over an edge goes there and does not jump.
const PACE: f32 = 1.5;
const TURN: f32 = 6.0;

/// The bones it moved, as the animation had them.
#[derive(Component)]
struct Unbent(Vec<(Entity, Transform)>);

pub fn check_feet(feet: &mut Feet) -> Result<(), String> {
    match feet.reach >= 0.0 && (0.0..90.0).contains(&feet.steepest) {
        true => Ok(()),
        false => {
            Err("a reach is 0 or more, and steepest from 0 up to, not including, 90 degrees".into())
        }
    }
}

/// The names of the hips and the legs, Rigify's where none are given.
fn bones(feet: &Feet) -> (String, Vec<Leg>) {
    let of = |side: &str| {
        let [thigh, shin, foot] =
            ["thigh", "shin", "foot"].map(|bone| format!("DEF-{bone}.{side}"));
        Leg { thigh, shin, foot }
    };
    let hips = Some(&feet.hips).filter(|name| !name.is_empty()).cloned();
    let legs = match feet.legs.is_empty() {
        true => ["L", "R"].map(of).to_vec(),
        false => feet.legs.clone(),
    };
    (hips.unwrap_or_else(|| "DEF-spine".into()), legs)
}

/// Refuses bones that the model of the entity doesn't have.
pub fn check(templates: &Templates, components: &Components) -> Result<(), String> {
    let Some(feet) = components.get("Feet") else {
        return Ok(());
    };
    let feet = Feet::deserialize(feet).map_err(|error| error.to_string())?;
    let path = components.get("Model").and_then(|path| path.as_str());
    let model = path.map(model::name_of).unwrap_or_default();
    // None yet: someone is about to choose it.
    if templates.clips(&model).is_none() {
        return Ok(());
    }
    let (hips, legs) = bones(&feet);
    let mut names = std::iter::once(hips).chain(
        legs.into_iter()
            .flat_map(|leg| [leg.thigh, leg.shin, leg.foot]),
    );
    match names.find(|name| !templates.has_node(&model, model::key(name))) {
        None => Ok(()),
        Some(name) => Err(format!(
            "Feet move the bones of the Model of their own entity, and it has no {name:?}; it has {:?}",
            templates.node_names(&model)
        )),
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(FixedPreUpdate, straighten.before(play))
        .add_systems(
            FixedPostUpdate,
            // On the ground where this tick leaves it, and before the end of the tick is taken for what is drawn.
            plant.after(PhysicsSystems::Last).before(script::deliver),
        );
}

fn straighten(world: &mut World) {
    let mut bent = world.query_filtered::<Entity, With<Unbent>>();
    let bent: Vec<Entity> = bent.iter(world).collect();
    for entity in bent {
        let Unbent(bones) = world.entity_mut(entity).take().expect("asked for");
        for (bone, place) in bones {
            if let Ok(mut bone) = world.get_entity_mut(bone) {
                bone.insert(place);
            }
        }
    }
}

fn plant(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    let mut all = world.query::<(&SceneId, Entity, &Feet)>();
    let mut all: Vec<(Id, Entity, Feet)> = (all.iter(world))
        .map(|(id, entity, feet)| (id.0, entity, feet.clone()))
        .collect();
    all.sort_unstable_by_key(|(id, ..)| *id);
    for (id, entity, feet) in all {
        let nodes = model::nodes_of(world, id, entity);
        let node = |name: &String| nodes.get(&model::key(name)).copied();
        let (hips, legs) = bones(&feet);
        let legs = legs
            .iter()
            .map(|leg| Some([node(&leg.thigh)?, node(&leg.shin)?, node(&leg.foot)?]));
        // The game may have taken a leg away.
        let (Some(hips), Some(legs)) = (node(&hips), legs.collect::<Option<Vec<[Entity; 3]>>>())
        else {
            continue;
        };
        let Footing(mut footing) = world.get(entity).cloned().unwrap_or_default();
        footing.resize_with(legs.len(), Foothold::default);
        let base = place_below(world, entity, None);
        for (foothold, [.., foot]) in footing.iter_mut().zip(&legs) {
            follow(world, space, entity, &feet, base, *foot, foothold);
        }

        let moved = std::iter::once(hips).chain(legs.iter().flatten().copied());
        let before = moved.filter_map(|bone| Some((bone, *world.get(bone)?)));
        let before = Unbent(before.collect());
        // Asked for before the hips move.
        let feet: Vec<Affine3A> = legs
            .iter()
            .map(|[.., foot]| place_below(world, *foot, None))
            .collect();
        let lowest = footing
            .iter()
            .map(|foothold| foothold.height)
            .fold(0.0, f32::min);
        let above = place_below(world, hips, None)
            * world
                .get::<Transform>(hips)
                .copied()
                .unwrap_or_default()
                .compute_affine()
                .inverse();
        if let Some(mut place) = world.get_mut::<Transform>(hips) {
            place.translation += above.inverse().transform_vector3(Vec3::Y * lowest);
        }
        let ahead = base.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
        for ((leg, foothold), foot) in legs.iter().zip(&footing).zip(feet) {
            let ankle: Vec3 = foot.translation.into();
            // On a slope a sole that is turned about the ankle needs more room below it.
            let sole = (ankle.y - base.translation.y).max(0.0) * (1.0 / foothold.normal.y - 1.0);
            let slope = Quat::from_rotation_arc(Vec3::Y, foothold.normal);
            let turned = slope * foot.to_scale_rotation_translation().1;
            bend(
                world,
                *leg,
                ankle + Vec3::Y * (foothold.height + sole),
                turned,
                ahead,
            );
        }
        for (bone, _) in &before.0 {
            ease(world, *bone);
        }
        world.entity_mut(entity).insert((Footing(footing), before));
    }
}

/// Moves a foothold towards the ground under the foot, by as much as it goes in a tick.
fn follow(
    world: &World,
    space: &mut SystemState<SpatialQuery>,
    entity: Entity,
    feet: &Feet,
    base: Affine3A,
    foot: Entity,
    foothold: &mut Foothold,
) {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let mut line = std::iter::successors(Some(entity), above);
    let body = line
        .find(|entity| world.get::<RigidBody>(*entity).is_some())
        .unwrap_or(entity);
    let is_ground = |collider: Entity| {
        world.get::<Sensor>(collider).is_none()
            && std::iter::successors(Some(collider), above).all(|part| part != body)
    };
    let ankle = place_below(world, foot, None).translation;
    let from = vec3(ankle.x, base.translation.y + feet.reach, ankle.z);
    let filter = SpatialQueryFilter::default();
    let hit = space.get(world).ok().and_then(|space| {
        space.cast_ray_predicate(
            from,
            Dir3::NEG_Y,
            2.0 * feet.reach,
            true,
            &filter,
            &is_ground,
        )
    });
    // One that begins inside of something tells nothing.
    let hit = hit.filter(|hit| hit.distance > 0.0 && hit.normal.y > 0.0);
    let (height, normal) = hit.map_or((0.0, Vec3::Y), |hit| {
        let steep = hit.normal.angle_between(Vec3::Y);
        let most = feet.steepest.to_radians().min(steep);
        (
            feet.reach - hit.distance,
            Vec3::Y.rotate_towards(hit.normal, most),
        )
    });
    let step = world.resource::<Time>().delta_secs();
    foothold.height += (height - foothold.height).clamp(-PACE * step, PACE * step);
    foothold.normal = foothold
        .normal
        .rotate_towards(normal, TURN * step)
        .normalize();
}

/// Turns a bone where it is, by a turn told in the axes of the world.
fn turn(world: &mut World, bone: Entity, by: impl FnOnce(Quat) -> Quat) {
    let place = place_below(world, bone, None)
        .to_scale_rotation_translation()
        .1;
    if let Some(mut local) = world.get_mut::<Transform>(bone) {
        let above = place * local.rotation.inverse();
        local.rotation = (above.inverse() * by(place)).normalize();
    }
}

/// Two-bone inverse kinematics: turns the thigh and the shin such that the foot comes to `goal`, or as near as the leg is
/// long, with the knee on the side where it was.
fn bend(
    world: &mut World,
    [thigh, shin, foot]: [Entity; 3],
    goal: Vec3,
    turned: Quat,
    ahead: Vec3,
) {
    let at = |bone| Vec3::from(place_below(world, bone, None).translation);
    let (hip, knee, ankle) = (at(thigh), at(shin), at(foot));
    let (upper, lower) = (knee - hip, ankle - knee);
    let (long, short) = (upper.length(), lower.length());
    let (Some(old), Some(new)) = ((ankle - hip).try_normalize(), (goal - hip).try_normalize())
    else {
        return;
    };
    // Never quite straight, where a knee has no side.
    let far = (goal - hip)
        .length()
        .clamp((long - short).abs() * 1.001, (long + short) * 0.9999);
    let swing = Quat::from_rotation_arc(old, new);
    let mut side = upper.reject_from_normalized(old);
    // A leg that is nearly straight bends ahead, the more so the straighter it is.
    let hint = ahead.reject_from_normalized(old).normalize_or_zero();
    side += hint * (0.02 * long - side.length()).max(0.0);
    let Some(side) = (swing * side).try_normalize() else {
        return;
    };
    let along = (long * long + far * far - short * short) / (2.0 * far);
    let out = (long * long - along * along).max(0.0).sqrt();
    let to_knee = new * along + side * out;
    let to_ankle = new * far - to_knee;
    let first = Quat::from_rotation_arc(upper.normalize(), to_knee.normalize());
    turn(world, thigh, |now| first * now);
    let second = Quat::from_rotation_arc((first * lower).normalize(), to_ankle.normalize());
    turn(world, shin, |now| second * now);
    turn(world, foot, |_| turned);
}
