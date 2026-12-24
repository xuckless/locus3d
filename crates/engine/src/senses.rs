//! What one notices of others: by sight, through a cone that nothing solid is in the way of, by touch, and by the sounds that
//! they make. It remembers where they were, and forgets.
//!
//! Each one looks a few times a second, in the ticks that its id gives it, all side by side from how things are at the end
//! of the tick, so that the same game notices the same. Places are in the world, which is where the engine's zero can't
//! change them; only the rays go from where that is now.

use std::f32::consts::TAU;

use avian3d::prelude::{
    Collider, ColliderOf, LinearVelocity, SimpleCollider, SpatialQuery, SpatialQueryFilter,
};
use bevy::ecs::system::SystemState;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::tasks::{ComputeTaskPool, ParallelSlice};
use locus_protocol::Id;
use serde_json::json;

use crate::TICK_HZ;
use crate::cameras::{place, shows_help};
use crate::character::others;
use crate::ids::{Ids, SceneId};
use crate::look::Selection;
use crate::mode::Game;
use crate::nav::Lines;
use crate::origin::{Origin, true_place};
use crate::signal;
use crate::sound::{self, Noise, Sounds};

/// Ticks between two looks.
pub const EVERY: u64 = 4;
const PAUSE: f32 = EVERY as f32 / TICK_HZ as f32;

/// Notices those with a `Presence`, and writes into `Noticed` who and where. Its signals, with the other's id: "noticed",
/// "unseen" when it neither sees nor touches one any more that it had noticed, "forgotten", and "heard" when it hears one of
/// whom it knew nothing new for a second.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Noticed)]
pub struct Senses {
    /// How far it sees, in metres.
    pub sight: f32,
    /// How wide the cone is in which it sees, in degrees; 360 is all around.
    pub cone: f32,
    /// Where its eyes are, as seen from this entity. They look along its -Z.
    pub eyes: Vec3,
    /// From which part of its `reach` it hears a sound that one with a `Presence` makes; behind a wall from less. 0 is deaf. It
    /// then knows the place, but is not sure of it before it sees or touches it.
    pub hearing: f32,
    /// Seconds until it notices what is near and in full view. Far away or half hidden it takes longer.
    pub reaction: f32,
    /// Seconds until it has forgotten one that it neither sees, hears nor touches.
    pub memory: f32,
    /// The sides that it notices. None: all.
    pub sides: Vec<String>,
}

impl Default for Senses {
    fn default() -> Self {
        Self {
            sight: 20.0,
            cone: 110.0,
            eyes: vec3(0.0, 0.7, 0.0),
            hearing: 1.0,
            reaction: 0.3,
            memory: 10.0,
            sides: Vec::new(),
        }
    }
}

/// Can be noticed by others with `Senses`, by the form of its `Solid`.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub struct Presence {
    /// Whose it is, such as "player" or "guards".
    pub side: String,
    /// From 0, unseen, to 1: how well it is seen. A script can lower it in the dark or in a bush.
    pub visible: f32,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            side: String::new(),
            visible: 1.0,
        }
    }
}

/// What the `Senses` of this entity have noticed, the most certain first. The engine writes it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Noticed(pub Vec<Notice>);

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Notice {
    /// The other's id.
    pub entity: u64,
    /// That of its `Presence`.
    pub side: String,
    pub state: NoticeState,
    /// The last sense that told of it.
    pub by: Sense,
    /// From 0 to 1. It grows while it is seen and goes down again after that. By hearing alone it is at most 0.9.
    pub certainty: f32,
    /// Where in the world it was last.
    pub place: Vec3,
    /// How it moved then, in metres a second.
    pub velocity: Vec3,
    /// Seconds since then.
    pub age: f32,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum NoticeState {
    /// Something is there, but it is not sure of it yet.
    #[default]
    Suspected,
    /// It sees or touches it.
    Present,
    /// It knows where it was.
    Remembered,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Sense {
    #[default]
    Sight,
    Touch,
    Hearing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// It is certain, and sees or touches it.
    Sure,
    /// No sense tells of it.
    Gone,
}

/// The state after a step, and the signal that tells of it.
fn next(state: NoticeState, step: Step) -> (NoticeState, Option<&'static str>) {
    use NoticeState::*;
    match (state, step) {
        (Suspected | Remembered, Step::Sure) => (Present, Some("noticed")),
        (Present, Step::Gone) => (Remembered, Some("unseen")),
        (state, _) => (state, None),
    }
}

pub fn check_senses(senses: &mut Senses) -> Result<(), String> {
    let Senses {
        sight,
        cone,
        hearing,
        reaction,
        memory,
        ..
    } = *senses;
    let is_right = [sight, hearing, reaction].iter().all(|value| *value >= 0.0)
        && (0.0..=360.0).contains(&cone)
        && memory > 0.0;
    (is_right.then_some(())).ok_or(
        "sight, hearing and reaction are not below zero, memory is above, cone is 0 to 360".into(),
    )
}

pub fn check_presence(presence: &mut Presence) -> Result<(), String> {
    (0.0..=1.0)
        .contains(&presence.visible)
        .then_some(())
        .ok_or("visible is from 0 to 1".into())
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, outlines.pipe(draw));
}

/// One that can be noticed.
struct Seen {
    id: Id,
    entity: Entity,
    presence: Presence,
    /// In the world.
    middle: DVec3,
    /// Half of its height.
    half: f32,
    velocity: Vec3,
}

/// One that notices, and what it remembers.
struct Watcher {
    id: Id,
    entity: Entity,
    senses: Senses,
    noticed: Noticed,
    /// In the world.
    eyes: DVec3,
    ahead: Vec3,
}

/// What it has noticed now, and the signals of that with the other's id.
type News = (Noticed, Vec<(&'static str, u64)>);

/// Runs at the end of the tick, when it is settled who touches whom.
pub fn notice(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    let now = world.resource::<Game>().tick();
    let mut watchers = world.query::<(&SceneId, Entity, &Senses, &Noticed)>();
    let mut watchers: Vec<Watcher> = (watchers.iter(world))
        .filter(|(id, ..)| (now + id.0.0).is_multiple_of(EVERY))
        .map(|(id, entity, senses, noticed)| {
            let at = true_place(world, entity);
            Watcher {
                id: id.0,
                entity,
                eyes: at.transform_point3(senses.eyes.as_dvec3()),
                ahead: at.transform_vector3(DVec3::NEG_Z).as_vec3(),
                senses: senses.clone(),
                noticed: noticed.clone(),
            }
        })
        .collect();
    if watchers.is_empty() {
        return;
    }
    watchers.sort_unstable_by_key(|watcher| watcher.id);
    let seen = present(world);
    let news: Vec<News> = {
        let world = &*world;
        let Ok(space) = space.get(world) else { return };
        let news = watchers.par_splat_map(ComputeTaskPool::get(), None, |_, some| {
            let news = |watcher: &Watcher| sense(world, &space, watcher, &seen);
            some.iter().map(news).collect::<Vec<_>>()
        });
        news.into_iter().flatten().collect()
    };
    for (watcher, (noticed, told)) in watchers.iter().zip(news) {
        if let Some(mut old) = world.get_mut::<Noticed>(watcher.entity) {
            old.set_if_neq(noticed);
        }
        for (signal, other) in told {
            let _ = signal::emit(world, watcher.id, signal, |_| json!(other));
        }
    }
}

/// All that can be noticed, the lowest id first.
fn present(world: &mut World) -> Vec<Seen> {
    let mut present = world.query::<(
        &SceneId,
        Entity,
        &Presence,
        Option<&Collider>,
        Option<&LinearVelocity>,
    )>();
    let mut present: Vec<Seen> = (present.iter(world))
        .map(|(id, entity, presence, form, velocity)| {
            let turn = place(world, entity).rotation();
            let form = form.map(|form| form.aabb(Vec3::ZERO, turn, 0.0));
            let middle = form.map_or(Vec3::ZERO, |form| form.center());
            Seen {
                id: id.0,
                entity,
                presence: presence.clone(),
                middle: true_place(world, entity).translation + middle.as_dvec3(),
                half: form.map_or(0.0, |form| form.size().y / 2.0),
                velocity: velocity.map_or(Vec3::ZERO, |velocity| velocity.0),
            }
        })
        .collect();
    present.sort_unstable_by_key(|one| one.id);
    present
}

/// One look around.
fn sense(world: &World, space: &SpatialQuery, watcher: &Watcher, all: &[Seen]) -> News {
    /// Steps follow each other: only what comes after so many seconds without news is told of as heard.
    const NEWS: f32 = 1.0;
    let senses = &watcher.senses;
    let mut notices = watcher.noticed.0.clone();
    let mut told = Vec::new();
    for notice in &mut notices {
        notice.age += PAUSE;
    }
    let own = others(world, watcher.entity);
    let wanted = |seen: &&Seen| {
        let is_ours = senses.sides.is_empty() || senses.sides.contains(&seen.presence.side);
        seen.entity != watcher.entity && is_ours
    };
    for seen in all.iter().filter(wanted) {
        let pair = (watcher.id.min(seen.id), watcher.id.max(seen.id));
        let touches = signal::touching(world).binary_search(&pair).is_ok();
        let gain = if touches {
            1.0
        } else {
            let part = sees(world, space, watcher, &own, seen);
            let far = watcher.eyes.distance(seen.middle) as f32;
            let near = 1.0 - 0.8 * far / senses.sight.max(0.01);
            part * near * PAUSE / senses.reaction.max(0.001)
        };
        let (by, gain, place) = if touches {
            (Sense::Touch, gain, seen.middle)
        } else if gain > 0.0 {
            (Sense::Sight, gain, seen.middle)
        } else if let Some((certainty, place)) = hears(world, space, watcher, &own, seen.id) {
            (Sense::Hearing, certainty, place)
        } else {
            continue;
        };
        let known = notices.iter().position(|notice| notice.entity == seen.id.0);
        let at = known.unwrap_or_else(|| {
            notices.push(Notice {
                entity: seen.id.0,
                ..default()
            });
            notices.len() - 1
        });
        let notice = &mut notices[at];
        if by == Sense::Hearing && (known.is_none() || notice.age >= NEWS) {
            told.push(("heard", notice.entity));
        }
        notice.certainty = match (by, notice.state) {
            (Sense::Hearing, _) => notice.certainty.max(gain),
            // It knows it again at once.
            (_, NoticeState::Remembered) => 1.0,
            _ => (notice.certainty + gain).min(1.0),
        };
        notice.by = by;
        notice.side.clone_from(&seen.presence.side);
        notice.place = place.as_vec3();
        notice.velocity = match by {
            Sense::Hearing => Vec3::ZERO,
            _ => seen.velocity,
        };
        notice.age = 0.0;
        let step = match by {
            Sense::Hearing => Some(Step::Gone),
            _ => (notice.certainty >= 1.0).then_some(Step::Sure),
        };
        if let Some(step) = step {
            let (state, signal) = next(notice.state, step);
            notice.state = state;
            told.extend(signal.map(|signal| (signal, notice.entity)));
        }
    }
    for notice in notices.iter_mut().filter(|notice| notice.age > 0.0) {
        notice.certainty -= PAUSE / senses.memory;
        let (state, signal) = next(notice.state, Step::Gone);
        notice.state = state;
        told.extend(signal.map(|signal| (signal, notice.entity)));
    }
    notices.retain(|notice| {
        let is_there = notice.certainty > 0.0;
        if !is_there && notice.state == NoticeState::Remembered {
            told.push(("forgotten", notice.entity));
        }
        is_there
    });
    notices.sort_by(|a, b| {
        let order = b.certainty.total_cmp(&a.certainty);
        order.then(a.entity.cmp(&b.entity))
    });
    (Noticed(notices), told)
}

/// How certain the sounds that one makes let it be, and from where the clearest comes.
fn hears(
    world: &World,
    space: &SpatialQuery,
    watcher: &Watcher,
    own: &SpatialQueryFilter,
    maker: Id,
) -> Option<(f32, DVec3)> {
    /// How certain it is of the faintest and the clearest.
    const CERTAIN: [f32; 2] = [0.3, 0.9];
    let origin = world.resource::<Origin>().0.as_dvec3();
    let clear = |noise: &Noise| {
        let far = watcher.eyes.distance(noise.at) as f32;
        let reach = noise.reach * watcher.senses.hearing;
        let clear = |reach: f32| (far < reach).then_some(1.0 - far / reach);
        let way = [watcher.eyes, noise.at].map(|place| (place - origin).as_vec3());
        clear(reach)?;
        match noise.muffles && sound::is_wall_between(world, space, own, way, Some(maker)) {
            true => clear(reach * sound::THROUGH),
            false => clear(reach),
        }
    };
    let noises = world.resource::<Sounds>().noises().iter();
    noises
        .filter(|noise| noise.maker == maker)
        .filter_map(|noise| Some((clear(noise)?, noise.at)))
        .max_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(clear, at)| (CERTAIN[0].lerp(CERTAIN[1], clear), at))
}

/// How much of it is in view, from 0 to 1.
fn sees(
    world: &World,
    space: &SpatialQuery,
    watcher: &Watcher,
    own: &SpatialQueryFilter,
    seen: &Seen,
) -> f32 {
    /// Its middle, near its top and near its bottom, by the half of its height.
    const LOOKS: [f32; 3] = [0.0, 0.8, -0.8];
    let to = (seen.middle - watcher.eyes).as_vec3();
    let eyes = (watcher.eyes - world.resource::<Origin>().0.as_dvec3()).as_vec3();
    let senses = &watcher.senses;
    if seen.presence.visible == 0.0
        || to.length() > senses.sight
        || watcher.ahead.angle_between(to).to_degrees() > senses.cone / 2.0
    {
        return 0.0;
    }
    let in_the_way = |collider: Entity| {
        let body = world.get::<ColliderOf>(collider).map(|of| of.body);
        collider != seen.entity && body != Some(seen.entity)
    };
    let is_clear = |up: &&f32| {
        let to = to + Vec3::Y * seen.half * **up;
        Dir3::new(to).is_ok_and(|way| {
            space
                .cast_ray_predicate(eyes, way, to.length(), true, own, &in_the_way)
                .is_none()
        })
    };
    let clear = LOOKS.iter().filter(is_clear).count();
    seen.presence.visible * clear as f32 / LOOKS.len() as f32
}

/// A line to draw, and its colour.
type Outline = (Vec<Vec3>, Color);

/// The cone of each chosen one with senses, and lines to what it has noticed.
fn outlines(world: &mut World) -> Vec<Outline> {
    /// Of an arc.
    const PARTS: usize = 32;
    let color = |state: NoticeState| match state {
        NoticeState::Suspected => Color::srgb(1.0, 0.85, 0.3),
        NoticeState::Present => Color::srgb(1.0, 0.2, 0.2),
        NoticeState::Remembered => Color::srgb(0.4, 0.6, 1.0),
    };
    if !shows_help(world) {
        return Vec::new();
    }
    let ids = world.resource::<Ids>();
    let chosen = (world.resource::<Selection>().0.iter()).filter_map(|id| ids.whole(*id));
    let mut all = Vec::new();
    for entity in chosen {
        let Some(senses) = world.get::<Senses>(entity) else {
            continue;
        };
        let at = place(world, entity);
        let eyes = at.transform_point(senses.eyes);
        let look = |turn: Quat| eyes + at.rotation() * turn * Vec3::NEG_Z * senses.sight;
        let half = senses.cone.to_radians() / 2.0;
        let part = |at: usize| at as f32 / PARTS as f32;
        // One arc in the level of the eyes and one upright, and what bounds them; and the rim of the cone.
        let to_eyes = (senses.cone < 360.0).then_some(eyes);
        let arcs = [Vec3::Y, Vec3::X].map(|axis| {
            let arc = (0..=PARTS)
                .map(|at| look(Quat::from_axis_angle(axis, half * (part(at) * 2.0 - 1.0))));
            to_eyes.into_iter().chain(arc).chain(to_eyes).collect()
        });
        let rim = (0..=PARTS)
            .map(|at| look(Quat::from_rotation_z(part(at) * TAU) * Quat::from_rotation_x(half)));
        let cone = arcs.into_iter().chain([rim.collect()]);
        all.extend(cone.map(|line| (line, color(NoticeState::Suspected))));
        for notice in world.get::<Noticed>(entity).iter().flat_map(|all| &all.0) {
            let at = notice.place - world.resource::<Origin>().0;
            let up = Vec3::Y * 0.5;
            all.push((vec![eyes, at, at + up, at - up], color(notice.state)));
        }
    }
    all
}

fn draw(In(outlines): In<Vec<Outline>>, mut gizmos: Gizmos<Lines>) {
    for (points, color) in outlines {
        gizmos.linestrip(points, color);
    }
}

#[cfg(test)]
mod tests {
    use super::{NoticeState::*, *};

    #[test]
    fn every_state_and_step() {
        let rows = [
            (Suspected, Step::Sure, Present, Some("noticed")),
            (Present, Step::Sure, Present, None),
            (Remembered, Step::Sure, Present, Some("noticed")),
            (Suspected, Step::Gone, Suspected, None),
            (Present, Step::Gone, Remembered, Some("unseen")),
            (Remembered, Step::Gone, Remembered, None),
        ];
        for (state, step, expected, signal) in rows {
            assert_eq!(next(state, step), (expected, signal), "{state:?} {step:?}");
        }
    }
}
