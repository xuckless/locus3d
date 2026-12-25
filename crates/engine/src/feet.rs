//! Feet on uneven ground: after each tick a ray looks for the ground under every foot, the model comes down as far as the
//! lowest foot has to, and the legs bend until each foot is on its ground, turned to the slope. The pose that the animation
//! gave comes back before the next one, so that nothing adds up, and `Footing` holds all that goes on from tick to tick.

use std::collections::BTreeMap;

use avian3d::prelude::{
    LinearVelocity, PhysicsSystems, RigidBody, Sensor, SpatialQuery, SpatialQueryFilter,
};
use bevy::ecs::system::SystemState;
use bevy::math::Affine3A;
use bevy::prelude::*;
use locus_protocol::{Components, Id};
use serde::Deserialize;

use crate::animation::{AnimationState, ease, play};
use crate::bones::{self, Found};
use crate::cameras::place;
use crate::character::{self, Stance};
use crate::ids::{Ids, SceneId};
use crate::instance::Templates;
use crate::ragdoll::Limb;
use crate::{model, script};

/// Puts the feet of the entity's `Model` on the ground while the game runs. The entity's own place counts as the level
/// ground that its animations were made on. Below a `Character` it does so only on the ground. The legs of some rigs are
/// found by themselves.
#[derive(Component, Reflect, Clone, Debug, Deserialize)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Feet {
    /// Empty: those of Rigify ("DEF-thigh.L", "DEF-shin.L", "DEF-foot.L" and the same on the right) or of Blender Studio's
    /// CloudRig ("DEF-Thigh1.L", "DEF-Shin1.L", "DEF-Foot.L").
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
pub struct Footing {
    /// How high a character was on the ground. None in the air.
    pub place: Option<f32>,
    /// How far the whole model goes up or down for them, more slowly than they do.
    pub hips: f32,
    /// In the order of the legs.
    pub feet: Vec<Foothold>,
}

#[derive(Reflect, Clone, Debug)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Foothold {
    /// How far the ground under this foot is above the entity's place. It follows the ground bit by bit.
    pub height: f32,
    /// Which way that ground faces.
    pub normal: Vec3,
    /// Where the animation had this foot, along X and Z of the world.
    pub place: Vec2,
    /// How far from there it is held, as it stands on the ground and may not slide.
    pub held: Vec2,
}

impl Default for Foothold {
    fn default() -> Self {
        Self {
            height: 0.0,
            normal: Vec3::Y,
            place: Vec2::ZERO,
            held: Vec2::ZERO,
        }
    }
}

/// A foot that the animation moves slower than this over the ground, in metres a second, is meant to stand still. It is
/// held there up to this far away, in metres.
const STILL: f32 = 0.4;
const HOLD: f32 = 0.1;
/// The same for a foot of which motion matching knows that it is down: there the mesh goes its own way for longer.
const LOCK: f32 = 0.2;

/// How a foothold follows the ground: by this much of what is left, or at least as fast as this, in metres and radians a
/// second. A foot that comes over an edge goes there and does not jump.
const SHARE: f32 = 0.2;
const PACE: f32 = 1.5;
const HIPS: f32 = 0.15;
/// How far a leg may be stretched where 1 is straight, if the animation doesn't do more.
const STRETCH: f32 = 0.98;
const TURN: f32 = 6.0;

/// The legs of known rigs, without the side.
const RIGS: [[&str; 3]; 2] = [
    ["DEF-thigh", "DEF-shin", "DEF-foot"],
    ["DEF-Thigh1", "DEF-Shin1", "DEF-Foot"],
];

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

/// The legs that are given or, without any, those of the first known rig that the model `has` all bones of.
fn legs(feet: &Feet, has: impl Fn(&str) -> bool) -> Vec<Leg> {
    if !feet.legs.is_empty() {
        return feet.legs.clone();
    }
    let rigs = RIGS.map(|bones| {
        ["L", "R"].map(|side| {
            let [thigh, shin, foot] = bones.map(|bone| format!("{bone}.{side}"));
            Leg { thigh, shin, foot }
        })
    });
    let mut rigs = rigs.into_iter();
    let whole = rigs.find(|legs| legs.iter().flat_map(Leg::bones).all(|bone| has(bone)));
    whole.map(Vec::from).unwrap_or_default()
}

impl Leg {
    fn bones(&self) -> [&String; 3] {
        [&self.thigh, &self.shin, &self.foot]
    }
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
    let has = |bone: &str| templates.has_node(&model, model::key(bone));
    let legs = legs(&feet, has);
    let missing = legs.iter().flat_map(Leg::bones).find(|bone| !has(bone));
    let trouble = match missing {
        Some(bone) => format!("the model has no bone {bone:?}"),
        None if legs.is_empty() => {
            r#"no legs of a known rig were found: name them, {"legs": [{"thigh": ..., "shin": ..., "foot": ...}]}"#.into()
        }
        None => return Ok(()),
    };
    Err(format!(
        "{trouble}; it has {:?}",
        templates.node_names(&model)
    ))
}

pub fn plugin(app: &mut App) {
    app.add_systems(FixedPreUpdate, straighten.before(play))
        .add_systems(
            FixedPostUpdate,
            // On the ground where this tick leaves it, and before the end of the tick is taken for what is drawn.
            plant.after(PhysicsSystems::Last).before(script::deliver),
        );
}

/// Has the bones of an entity come back to where they are now before the next pose.
pub fn remember(world: &mut World, entity: Entity, bones: &[Entity]) {
    let kept = world.entity_mut(entity).take::<Unbent>();
    let mut kept = kept.map_or(Vec::new(), |kept| kept.0);
    for bone in bones {
        if kept.iter().all(|(known, _)| known != bone)
            && let Some(place) = world.get(*bone)
        {
            kept.push((*bone, *place));
        }
    }
    world.entity_mut(entity).insert(Unbent(kept));
}

/// By entity what `remember` was told of its bones: where, how turned and how large they were.
pub type Kept = BTreeMap<Id, Vec<(Id, (Vec3, Quat, Vec3))>>;

/// For a saved game, whose bones are saved as they are shown. A loaded one would else add to that.
pub fn keep(world: &mut World) -> Kept {
    let mut bent = world.query::<(&SceneId, &Unbent)>();
    let id = |entity| world.get::<SceneId>(entity).map(|id| id.0);
    let keep = |(bone, place): &(Entity, Transform)| {
        Some((id(*bone)?, (place.translation, place.rotation, place.scale)))
    };
    (bent.iter(world))
        .map(|(id, Unbent(bones))| (id.0, bones.iter().filter_map(keep).collect()))
        .collect()
}

pub fn go_on(world: &mut World, kept: Kept) {
    for (id, bones) in kept {
        let bones = bones
            .into_iter()
            .filter_map(|(bone, (translation, rotation, scale))| {
                let place = Transform {
                    translation,
                    rotation,
                    scale,
                };
                Some((bones::wake(world, bone)?, place))
            });
        let bones = Unbent(bones.collect());
        if let Some(entity) = world.resource::<Ids>().whole(id) {
            world.entity_mut(entity).insert(bones);
        }
    }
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

pub fn plant(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    let mut all = world.query::<(&SceneId, Entity, &Feet)>();
    let mut all: Vec<(Id, Entity, Feet)> = (all.iter(world))
        .map(|(id, entity, feet)| (id.0, entity, feet.clone()))
        .collect();
    all.sort_unstable_by_key(|(id, ..)| *id);
    for (id, entity, feet) in all {
        let nodes = model::live_nodes(world, id, entity);
        let node = |name: &String| nodes.get(&model::key(name)).copied();
        let legs = legs(&feet, |bone| nodes.contains_key(&model::key(bone)));
        let state = world.get::<AnimationState>(entity);
        let down = legs.iter().map(|leg| state?.is_down(&leg.foot));
        let down: Vec<Option<bool>> = down.collect();
        let legs = legs.iter().map(|leg| {
            let [thigh, shin, foot] = leg.bones().map(node);
            Some([thigh?, shin?, foot?])
        });
        // The game may have taken a leg away.
        let (Some(top), Some(legs)) = (
            nodes.get(&model::ROOT).copied(),
            legs.collect::<Option<Vec<[Found; 3]>>>(),
        ) else {
            continue;
        };
        let top = bones::hold(world, top);
        // A foot with its toes.
        let legs: Vec<[Entity; 3]> = (legs.into_iter())
            .map(|[thigh, shin, foot]| {
                let foot = bones::hold_tree(world, foot);
                [bones::hold(world, thigh), bones::hold(world, shin), foot]
            })
            .collect();
        let Footing {
            place: was,
            mut hips,
            feet: mut footing,
        } = world.get(entity).cloned().unwrap_or_default();
        footing.resize_with(legs.len(), Foothold::default);
        let base = place(world, entity).affine();
        let step = world.resource::<Time>().delta_secs();
        let walker = character::above(world, entity).and_then(|walker| world.get::<Stance>(walker));
        let floor = walker.and_then(|stance| stance.ground.as_ref());
        let stands = walker.is_none() || floor.is_some();
        // A character that goes up or down on its own takes a step or a slope, and its feet stay where they are. What it
        // stands on lifts them too.
        let now = floor.map(|_| base.translation.y);
        let floor = floor.and_then(|floor| world.resource::<Ids>().whole(Id(floor.entity)));
        let rides = floor.and_then(|floor| world.get::<LinearVelocity>(floor));
        let rides = rides.map_or(Vec3::ZERO, |velocity| velocity.0 * step);
        let rise = now.zip(was).map_or(0.0, |(now, was)| now - was - rides.y);
        // Farther than that it was put somewhere else.
        let rise = if rise.abs() < feet.reach { rise } else { 0.0 };
        hips = (hips - rise).clamp(-feet.reach, feet.reach);
        for ((foothold, [.., foot]), down) in footing.iter_mut().zip(&legs).zip(down) {
            foothold.height = (foothold.height - rise).clamp(-feet.reach, feet.reach);
            let ankle = place(world, *foot).translation().xz();
            foothold.hold(ankle, rides.xz(), step, stands, down);
            let ground = match stands {
                true => ground(world, space, entity, &feet, base, *foot, foothold.held),
                false => Foothold::default(),
            };
            foothold.follow(ground, step);
        }

        let moved: Vec<Entity> = std::iter::once(top)
            .chain(legs.iter().flatten().copied())
            .collect();
        remember(world, entity, &moved);
        let ahead = base.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
        // Both before the model moves: where each foot goes, and how far up its leg lets the model go.
        let (mut goals, mut most) = (Vec::new(), f32::INFINITY);
        for ([thigh, shin, foot], foothold) in legs.iter().zip(&footing) {
            let [hip, knee] = [thigh, shin].map(|bone| place(world, *bone).translation());
            let foot = place(world, *foot);
            let ankle = foot.translation();
            // On a slope a sole that is turned about the ankle needs more room below it.
            let sole = (ankle.y - base.translation.y).max(0.0) * (1.0 / foothold.normal.y - 1.0);
            let goal = ankle + vec3(foothold.held.x, foothold.height + sole, foothold.held.y);
            let slope = Quat::from_rotation_arc(Vec3::Y, foothold.normal);
            goals.push((goal, slope * foot.rotation()));
            let long = (hip.distance(knee) + knee.distance(ankle)) * STRETCH;
            let long = long.max(hip.distance(ankle));
            let level = (goal - hip).xz().length_squared();
            most = most.min(goal.y - hip.y + (long * long - level).max(0.0).sqrt());
        }
        // Over the middle of the feet, as one does on stairs, or as low as the lowest foot needs.
        let heights = footing.iter().map(|foothold| foothold.height);
        let middle = heights.sum::<f32>() / footing.len().max(1) as f32;
        hips += (middle.min(most) - hips) * HIPS;
        if let Some(mut top) = world.get_mut::<Transform>(top) {
            top.translation += base.inverse().transform_vector3(Vec3::Y * hips);
        }
        for (leg, (goal, turned)) in legs.iter().zip(goals) {
            bend(world, *leg, goal, turned, ahead);
        }
        for bone in moved {
            ease(world, bone);
        }
        let footing = Footing {
            place: now,
            hips,
            feet: footing,
        };
        world.entity_mut(entity).insert(footing);
    }
}

impl Foothold {
    /// `down` is what is known of the foot. Else how fast it goes tells whether it is down.
    fn hold(&mut self, place: Vec2, rides: Vec2, seconds: f32, stands: bool, down: Option<bool>) {
        let went = place - self.place - rides;
        self.place = place;
        let (is_down, most) = match down {
            // One that goes farther in a tick was put somewhere else.
            Some(down) => (down && went.length() < LOCK, LOCK),
            None => (went.length() < STILL * seconds, HOLD),
        };
        self.held = match stands && is_down {
            true => (self.held - went).clamp_length_max(most),
            false => self.held * (1.0 - SHARE),
        };
    }

    fn follow(&mut self, to: Self, seconds: f32) {
        let left = to.height - self.height;
        let most = (PACE * seconds).max(left.abs() * SHARE);
        self.height += left.clamp(-most, most);
        let turned = self.normal.rotate_towards(to.normal, TURN * seconds);
        self.normal = turned.normalize();
    }
}

/// How far ahead of the ankle a foot ends, where 1 is the bone of its toes.
const TIP: f32 = 1.6;

/// Whether a collider stops others and is none of the entity's own.
pub fn others(world: &World, entity: Entity) -> impl Fn(Entity) -> bool {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let mut line = std::iter::successors(Some(entity), above);
    let body = line
        .find(|entity| world.get::<RigidBody>(*entity).is_some())
        .unwrap_or(entity);
    move |collider| {
        let own = world
            .get::<Limb>(collider)
            .is_some_and(|limb| limb.of == entity);
        !own && world.get::<Sensor>(collider).is_none()
            && std::iter::successors(Some(collider), above).all(|part| part != body)
    }
}

/// What is under a foot, its heel or its toes, whichever is higher: on stairs it stands with both on one step. Where there
/// is nothing, the ground is level at the entity's place.
fn ground(
    world: &World,
    space: &mut SystemState<SpatialQuery>,
    entity: Entity,
    feet: &Feet,
    base: Affine3A,
    foot: Entity,
    held: Vec2,
) -> Foothold {
    let is_ground = others(world, entity);
    let ankle = place(world, foot).translation();
    let toes = world.get::<Children>(foot).into_iter().flatten();
    let toes = toes.map(|bone| (place(world, *bone).translation() - ankle).with_y(0.0) * TIP);
    let toes = toes.max_by(|a, b| a.length().total_cmp(&b.length()));
    let filter = SpatialQueryFilter::default();
    let below = |ahead: Vec3| {
        let from =
            (ankle + vec3(held.x, 0.0, held.y) + ahead).with_y(base.translation.y + feet.reach);
        let most = 2.0 * feet.reach;
        let hit = (space.get(world).ok()?).cast_ray_predicate(
            from,
            Dir3::NEG_Y,
            most,
            true,
            &filter,
            &is_ground,
        )?;
        // One that begins inside of something tells nothing.
        (hit.distance > 0.0 && hit.normal.y > 0.0).then(|| {
            let steep = hit.normal.angle_between(Vec3::Y);
            let most = feet.steepest.to_radians().min(steep);
            Foothold {
                // Of that ground where the ankle is.
                height: feet.reach - hit.distance + hit.normal.dot(ahead) / hit.normal.y,
                normal: Vec3::Y.rotate_towards(hit.normal, most),
                ..default()
            }
        })
    };
    let found = [Some(Vec3::ZERO), toes]
        .into_iter()
        .flatten()
        .filter_map(below);
    let found = found.filter(|foothold| foothold.height <= feet.reach);
    let highest = found.max_by(|a, b| a.height.total_cmp(&b.height));
    highest.unwrap_or_default()
}

/// Turns a bone where it is, by a turn told in the axes of the world.
fn turn(world: &mut World, bone: Entity, by: impl FnOnce(Quat) -> Quat) {
    let now = place(world, bone).rotation();
    if let Some(mut local) = world.get_mut::<Transform>(bone) {
        let above = now * local.rotation.inverse();
        local.rotation = (above.inverse() * by(now)).normalize();
    }
}

/// Two-bone inverse kinematics: turns the thigh and the shin such that the foot comes to `goal`, or as near as the leg is
/// long, with the knee on the side where it was.
pub fn bend(
    world: &mut World,
    [thigh, shin, foot]: [Entity; 3],
    goal: Vec3,
    turned: Quat,
    ahead: Vec3,
) {
    let at = |bone| place(world, bone).translation();
    let (hip, knee, ankle) = (at(thigh), at(shin), at(foot));
    let Some(to) = self::knee(hip, knee, ankle, goal, ahead) else {
        return;
    };
    let (upper, lower) = (knee - hip, ankle - knee);
    let first = Quat::from_rotation_arc(upper.normalize(), (to - hip).normalize());
    turn(world, thigh, |now| first * now);
    let second = Quat::from_rotation_arc((first * lower).normalize(), (goal - to).normalize());
    turn(world, shin, |now| second * now);
    turn(world, foot, |_| turned);
}

/// Where the knee of a leg goes when its foot goes to `goal`.
pub fn knee(hip: Vec3, knee: Vec3, ankle: Vec3, goal: Vec3, ahead: Vec3) -> Option<Vec3> {
    let upper = knee - hip;
    let (long, short) = (upper.length(), ankle.distance(knee));
    let (old, new) = (
        (ankle - hip).try_normalize()?,
        (goal - hip).try_normalize()?,
    );
    // Never quite straight, where a knee has no side.
    let far = (goal - hip)
        .length()
        .clamp((long - short).abs() * 1.001, (long + short) * 0.9999);
    let swing = Quat::from_rotation_arc(old, new);
    let mut side = upper.reject_from_normalized(old);
    // A leg that is nearly straight bends ahead, the more so the straighter it is.
    let hint = ahead.reject_from_normalized(old).normalize_or_zero();
    side += hint * (0.02 * long - side.length()).max(0.0);
    let side = (swing * side).try_normalize()?;
    let along = (long * long + far * far - short * short) / (2.0 * far);
    let out = (long * long - along * along).max(0.0).sqrt();
    Some(hip + new * along + side * out)
}
