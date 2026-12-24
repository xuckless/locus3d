//! A camera that follows an entity and turns about it, as in a third-person game. It is put in place at the end of each
//! tick and drawn between two ticks like all that moves.

use avian3d::prelude::*;
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy_transform_interpolation::prelude::{RotationInterpolation, TranslationInterpolation};
use locus_protocol::Id;

use crate::cameras::{place, put};
use crate::character::{self, Character};
use crate::ids::{Ids, SceneId};
use crate::{TICK_HZ, action};

/// Makes a camera follow an entity. Its `Orbit` says from which side.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Orbit, TranslationInterpolation, RotationInterpolation)]
pub struct Follow {
    /// The id of the entity.
    pub target: u64,
    /// How far above the entity's place it looks, in metres.
    pub height: f32,
    /// How far away it is where nothing is in the way, in metres.
    pub distance: f32,
    /// An action of input.json with two axes: by how many degrees it turns in each tick, right and up.
    pub turned_by: String,
    /// The `pitch` it can get to, in degrees.
    pub lowest: f32,
    pub highest: f32,
    /// How near a wall may come to it, in metres. At least as much as its Lens has as `near`.
    pub room: f32,
    /// In about this many seconds it makes up for a step or a turn of the entity. With 0 it is always there.
    pub lag: f32,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            target: 0,
            height: 0.6,
            distance: 5.0,
            turned_by: "look".into(),
            lowest: -70.0,
            highest: 40.0,
            room: 0.2,
            lag: 0.08,
        }
    }
}

/// Where a camera with `Follow` looks, and all else that its next tick goes on from.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Orbit {
    /// In degrees, turned left from -Z. The `heading` of a `Steer` takes it, so that forward is away from the camera.
    pub yaw: f32,
    /// In degrees. Below 0 it looks down.
    pub pitch: f32,
    /// The point it looked at, none before the first tick.
    pub at: Option<Vec3>,
    /// How far it was from there.
    pub reach: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -15.0,
            at: None,
            reach: 0.0,
        }
    }
}

pub fn check_follow(follow: &mut Follow) -> Result<(), String> {
    let pitches = -89.0..=89.0;
    if !(pitches.contains(&follow.lowest) && pitches.contains(&follow.highest))
        || follow.lowest > follow.highest
    {
        return Err("lowest and highest are degrees from -89 to 89, the lowest first".into());
    }
    match follow.distance >= 0.0 && follow.room > 0.0 && follow.lag >= 0.0 {
        true => Ok(()),
        false => Err("room must be above zero, distance and lag not below it".into()),
    }
}

/// At the end of a tick, when all bodies are where they will be drawn.
pub fn follow(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    let mut cameras = world.query_filtered::<(&SceneId, Entity), With<Follow>>();
    let mut cameras: Vec<_> = (cameras.iter(world))
        .map(|(id, camera)| (id.0, camera))
        .collect();
    cameras.sort_unstable();
    for (_, camera) in cameras {
        let Some((orbit, place)) = next(world, space, camera) else {
            continue;
        };
        put(world, camera, place);
        if let Some(mut now) = world.get_mut::<Orbit>(camera) {
            *now = orbit;
        }
    }
}

fn next(
    world: &World,
    space: &mut SystemState<SpatialQuery>,
    camera: Entity,
) -> Option<(Orbit, Transform)> {
    let settings = world.get::<Follow>(camera)?;
    let mut orbit = world.get::<Orbit>(camera)?.clone();
    let target = world.resource::<Ids>().get(Id(settings.target))?;
    let space = space.get(world).ok()?;

    // A project without that action has a camera that only follows.
    let turned = action::read(world, &settings.turned_by);
    let turned = turned.map_or(Vec2::ZERO, |action| action.value);
    orbit.yaw = character::angle((orbit.yaw - turned.x).to_radians()).to_degrees();
    orbit.pitch = (orbit.pitch + turned.y).clamp(settings.lowest, settings.highest);
    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        orbit.yaw.to_radians(),
        orbit.pitch.to_radians(),
        0.0,
    );

    let ball = Collider::sphere(settings.room);
    let filter = character::others(world, target.stands_for());
    // What is light or walks about would make it jump to and fro.
    let blocks = |collider: Entity| {
        let body = (world.get::<ColliderOf>(collider)).map_or(collider, |of| of.body);
        !world
            .get::<RigidBody>(body)
            .is_some_and(RigidBody::is_dynamic)
            && world.get::<Character>(body).is_none()
            && world.get::<Sensor>(collider).is_none()
    };
    // As far from a point to another as nothing is in the way.
    let free = |from: Vec3, to: Vec3| {
        let Ok((ahead, far)) = Dir3::new_and_length(to - from) else {
            return 0.0;
        };
        let config = ShapeCastConfig {
            ignore_origin_penetration: true,
            ..ShapeCastConfig::from_max_distance(far)
        };
        let hit = space.cast_shape_predicate(
            &ball,
            from,
            Quat::IDENTITY,
            ahead,
            &config,
            &filter,
            &blocks,
        );
        hit.map_or(far, |hit| hit.distance)
    };

    let middle = place(world, target).translation();
    let goal = middle + Vec3::Y * settings.height;
    let share = match settings.lag > 0.0 {
        true => 1.0 - (-1.0 / (settings.lag * TICK_HZ as f32)).exp(),
        false => 1.0,
    };
    // One that is suddenly somewhere else is not followed all the way there.
    let was = orbit
        .at
        .filter(|at| at.distance(goal) < settings.distance.max(1.0));
    let at = was.map_or(goal, |at| at.lerp(goal, share));
    // Behind a corner, or under a low roof.
    let at = middle + (at - middle).normalize_or_zero() * free(middle, at);
    let away = rotation * Vec3::Z;
    let most = free(at, at + away * settings.distance);
    // In at once, so that no wall is ever between, and out again slowly.
    orbit.reach = match was {
        Some(_) => most.min(orbit.reach + (settings.distance - orbit.reach) * share),
        None => most,
    };
    orbit.at = Some(at);
    let place = Transform::from_translation(at + away * orbit.reach).with_rotation(rotation);
    Some((orbit, place))
}
