//! Where bodies strike: an entity whose body, or a bone of whose `Ragdoll`, comes against something fast emits "struck". By
//! the ticks and sorted, so that it is the same in every run.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use avian3d::prelude::ContactGraph;
use bevy::prelude::*;
use locus_protocol::Id;
use serde_json::json;

use crate::ids::{SceneId, owner};
use crate::mode::Game;
use crate::origin::Origin;
use crate::ragdoll::Limb;
use crate::signal;

const STRUCK: &str = "struck";
/// Slower than this, in metres a second, is no strike.
const LEAST: f32 = 1.0;
/// So many ticks after one, the same bone or body is not said to strike again: what falls bounces and slides.
const PAUSE: u64 = 10;

/// What strikes: an entity, or one of its bones.
type Striker = (Id, Option<String>);

#[derive(Resource, Default)]
pub struct Strikes {
    /// The tick in which each was last said to.
    last: BTreeMap<Striker, u64>,
    /// How fast the colliders of the last tick came together. Avian keeps that number for as long as they lie still, and
    /// it is no new strike then.
    known: BTreeMap<[Entity; 2], f32>,
}

struct Strike {
    what: Striker,
    against: Option<Id>,
    at: Vec3,
    /// Away from what it struck.
    normal: Vec3,
    speed: f32,
    impulse: f32,
}

fn striker(world: &World, collider: Entity) -> Option<Striker> {
    match world.get::<Limb>(collider) {
        Some(limb) => {
            let bone = world.get::<Name>(limb.bone).map(Name::to_string);
            Some((world.get::<SceneId>(limb.of)?.0, bone))
        }
        None => Some((owner(world, collider)?, None)),
    }
}

/// At the end of a tick, when the physics has stopped what ran into something.
pub fn strike(world: &mut World) {
    let origin = world.resource::<Origin>().0;
    let tick = world.resource::<Game>().tick();
    let known = std::mem::take(&mut world.resource_mut::<Strikes>().known);
    let mut still = BTreeMap::new();
    let mut found = Vec::new();
    let contacts = world.resource::<ContactGraph>();
    let touching = (contacts.iter_active_touching()).chain(contacts.iter_sleeping_touching());
    for pair in touching {
        let points = (pair.manifolds.iter())
            .flat_map(|manifold| manifold.points.iter().map(|point| (manifold.normal, point)));
        // The speed is that before they were stopped, and below 0 where they come together.
        let hard = points.filter(|(_, point)| point.normal_impulse > 0.0);
        let Some((normal, point)) =
            hard.min_by(|a, b| a.1.normal_speed.total_cmp(&b.1.normal_speed))
        else {
            continue;
        };
        if -point.normal_speed < LEAST {
            continue;
        }
        let colliders = [pair.collider1, pair.collider2];
        still.insert(colliders, point.normal_speed);
        if known.get(&colliders) == Some(&point.normal_speed) {
            continue;
        }
        let one = striker(world, pair.collider1);
        let two = striker(world, pair.collider2);
        let ids = [&one, &two].map(|what| what.as_ref().map(|(id, _)| *id));
        if ids[0] == ids[1] {
            continue;
        }
        for (what, against, normal) in [(one, ids[1], -normal), (two, ids[0], normal)] {
            let Some(what) = what else {
                continue;
            };
            found.push(Strike {
                what,
                against,
                at: point.point + origin,
                normal,
                speed: -point.normal_speed,
                impulse: pair.total_normal_impulse_magnitude(),
            });
        }
    }
    // Of each the hardest.
    found.sort_by(|a, b| {
        let place = |strike: &Strike| strike.at.to_array().map(f32::to_bits);
        (a.what.cmp(&b.what))
            .then(b.speed.total_cmp(&a.speed))
            .then_with(|| (Reverse(a.against), place(a)).cmp(&(Reverse(b.against), place(b))))
    });
    found.dedup_by(|a, b| a.what == b.what);
    let mut strikes = world.resource_mut::<Strikes>();
    strikes.known = still;
    strikes.last.retain(|_, last| tick - *last < PAUSE);
    found.retain(|strike| !strikes.last.contains_key(&strike.what));
    for strike in &found {
        strikes.last.insert(strike.what.clone(), tick);
    }
    for strike in found {
        let (id, bone) = strike.what;
        let data = json!({
            "entity": strike.against, "bone": bone, "place": strike.at.to_array(),
            "normal": strike.normal.to_array(),
            "speed": strike.speed, "impulse": strike.impulse,
        });
        // It has an id, so it is in the scene.
        let _ = signal::emit(world, id, STRUCK, |_| data);
    }
}
