//! Chains of bones that swing by themselves: ponytails, tails, ears, straps. After each tick every bone of a chain is a weight
//! at its end that is drawn to where the animation has it, falls, and stays out of the body and off the ground. That it goes
//! one bone after the other, from the first, is after the spring bones of VRM
//! (https://github.com/vrm-c/vrm-specification, VRMC_springBone); the springs are our own.

use std::f32::consts::TAU;

use avian3d::prelude::{Collider, Gravity, SpatialQuery, SpatialQueryFilter};
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use locus_protocol::{Components, Id};
use serde::Deserialize;

use crate::animation::{ease, share};
use crate::bones::{self, Found};
use crate::cameras::place;
use crate::ids::SceneId;
use crate::instance::Templates;
use crate::ragdoll::{self, pieces};
use crate::{feet, follow, model, script};

/// Has chains of bones of the entity's `Model` swing while the game runs, such as a ponytail, a tail or the ends of a
/// scarf. They keep out of the entity's own body, which is found as for a `Ragdoll`, and off the ground.
#[derive(Component, Reflect, Clone, Debug, Default, Deserialize)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Jiggle {
    pub chains: Vec<Chain>,
}

#[derive(Reflect, Clone, Debug, Deserialize)]
#[serde(default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Chain {
    /// The first bone that swings, by name. All bones below it do too, but for those that begin another chain.
    pub bone: String,
    /// How stiff it is: how often in a second it would swing about where the animation has it. 0 hangs like a rope, 1 is
    /// soft, 5 hardly gives way.
    pub swings: f32,
    /// How soon it comes to rest: at 0 hardly, at 1 without swinging back.
    pub damping: f32,
    /// How much of the world's gravity draws it down.
    pub gravity: f32,
    /// How far each bone may turn away from where the animation has it, in degrees.
    pub bend: f32,
    /// How thick it is, in metres from its middle: so far it keeps from the body and the ground.
    pub radius: f32,
}

impl Default for Chain {
    fn default() -> Self {
        Self {
            bone: String::new(),
            swings: 1.5,
            damping: 0.3,
            gravity: 1.0,
            bend: 40.0,
            radius: 0.03,
        }
    }
}

/// All that the chains of an entity go on from.
#[derive(Component, Default)]
struct Swinging {
    /// The first bones, as they were given.
    roots: Vec<String>,
    /// Those above come first.
    links: Vec<Link>,
    /// The entity's body: bones and their forms.
    body: Vec<(Entity, Collider)>,
    /// Where the animation had it all in the last tick.
    seen: Vec<Vec3>,
    /// For so many ticks it is still.
    still: u32,
}

struct Link {
    bone: Entity,
    chain: usize,
    /// Its end, as the bone sees it.
    tip: Vec3,
    /// None until its first tick.
    now: Option<Swing>,
    /// How far it is turned from where the animation has it.
    turn: Quat,
}

/// The end of a bone, in the world.
#[derive(Clone, Copy)]
struct Swing {
    at: Vec3,
    velocity: Vec3,
    /// Where it would be if it alone did not swing.
    aim: Vec3,
}

/// Farther than this in one tick, in metres, nobody went: it was put somewhere else, and the chain with it.
const LEAP: f32 = 1.0;
/// Nothing carries the end of a bone along faster than this, in metres a second, or hair would whip when someone turns at
/// once.
const FAST: f32 = 4.0;
/// What moves less than this in a tick, in metres, is still.
const STILL: f32 = 2e-5;
/// After so many still ticks a chain is held as it is, and only in one of so many looks for what has come near.
const REST: u32 = 20;
/// Farther than this from every camera of the scene, in metres, chains go with the animation. What is seen from a window does
/// not count, or a script would read other places on another screen.
const FAR: f32 = 40.0;
/// How often it looks for a place that is as far away as the bone is long and in nothing else.
const TRIES: usize = 4;
/// How long a chain of a single bone is, in metres. Files don't say.
const LONE: f32 = 0.1;

pub fn check_jiggle(jiggle: &mut Jiggle) -> Result<(), String> {
    let is_right = |chain: &Chain| {
        chain.swings >= 0.0
            && (0.0..=1.0).contains(&chain.damping)
            && chain.gravity.is_finite()
            && (0.0..=180.0).contains(&chain.bend)
            && chain.radius >= 0.0
    };
    jiggle.chains.iter().all(is_right).then_some(()).ok_or(
        "a chain's swings and radius are 0 or more, its damping is from 0 to 1 and its bend from 0 to 180 degrees".into(),
    )
}

/// Refuses bones that the model of the entity doesn't have.
pub fn check(templates: &Templates, components: &Components) -> Result<(), String> {
    let Some(jiggle) = components.get("Jiggle") else {
        return Ok(());
    };
    let jiggle = Jiggle::deserialize(jiggle).map_err(|error| error.to_string())?;
    let path = components.get("Model").and_then(|path| path.as_str());
    let model = path.map(model::name_of).unwrap_or_default();
    // None yet: someone is about to choose it.
    if templates.clips(&model).is_none() {
        return Ok(());
    }
    let mut bones = jiggle.chains.iter().map(|chain| &chain.bone);
    match bones.find(|bone| !templates.has_node(&model, model::key(bone))) {
        Some(bone) => Err(format!(
            "the model has no bone {bone:?}; it has {:?}",
            templates.node_names(&model)
        )),
        None => Ok(()),
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        FixedPostUpdate,
        swing
            .after(ragdoll::show)
            .before(follow::follow)
            .before(script::deliver),
    )
    .add_observer(|gone: On<Remove<Jiggle>>, mut commands: Commands| {
        commands.entity(gone.entity).try_remove::<Swinging>();
    });
}

/// Moves what chains remember of the world.
pub fn move_by(world: &mut World, by: Vec3) {
    for mut swinging in world.query::<&mut Swinging>().iter_mut(world) {
        for now in (swinging.links.iter_mut()).filter_map(|link| link.now.as_mut()) {
            now.at += by;
            now.aim += by;
        }
        swinging.seen.iter_mut().for_each(|at| *at += by);
    }
}

struct Job {
    entity: Entity,
    swinging: Swinging,
    /// How its bones are turned now.
    turned: Vec<(Entity, Quat)>,
}

pub fn swing(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    let mut all = world.query_filtered::<(&SceneId, Entity), With<Jiggle>>();
    let mut all: Vec<(Id, Entity)> = (all.iter(world))
        .map(|(id, entity)| (id.0, entity))
        .collect();
    all.sort_unstable();
    let mut eyes = world.query_filtered::<Entity, (With<Camera3d>, With<SceneId>)>();
    let eyes: Vec<Vec3> = (eyes.iter(world))
        .map(|eye| place(world, eye).translation())
        .collect();
    let mut jobs = Vec::new();
    for (id, entity) in all {
        let at = place(world, entity).translation();
        if !eyes.is_empty() && eyes.iter().all(|eye| eye.distance(at) > FAR) {
            world.entity_mut(entity).remove::<Swinging>();
            continue;
        }
        let known = world.get_mut::<Swinging>(entity);
        let mut swinging = known.map_or_else(default, |mut known| std::mem::take(&mut *known));
        if !swinging.is_whole(world, entity) {
            swinging = begin(world, id, entity);
        }
        // Else its model is not there yet.
        if !swinging.links.is_empty() {
            jobs.push(Job {
                entity,
                swinging,
                turned: Vec::new(),
            });
        }
    }
    let seen = &*world;
    if let Ok(space) = space.get(seen) {
        share(&mut jobs, |job| job.work(seen, &space));
    }
    for job in jobs {
        let bones: Vec<Entity> = job.turned.iter().map(|(bone, _)| *bone).collect();
        feet::remember(world, job.entity, &bones);
        for (bone, turn) in job.turned {
            if let Some(mut place) = world.get_mut::<Transform>(bone) {
                place.rotation = turn;
            }
            ease(world, bone);
        }
        match world.get_mut::<Swinging>(job.entity) {
            Some(mut known) => *known = job.swinging,
            None => drop(world.entity_mut(job.entity).insert(job.swinging)),
        }
    }
}

impl Swinging {
    fn is_whole(&self, world: &World, entity: Entity) -> bool {
        let links = self.links.iter().map(|link| link.bone);
        let mut bones = links.chain(self.body.iter().map(|(bone, _)| *bone));
        let chains = &world.get::<Jiggle>(entity).expect("listed").chains;
        !self.links.is_empty()
            && (self.roots.iter()).eq(chains.iter().map(|chain| &chain.bone))
            && bones.all(|bone| world.get_entity(bone).is_ok())
    }
}

fn begin(world: &mut World, id: Id, entity: Entity) -> Swinging {
    let nodes = model::live_nodes(world, id, entity);
    let jiggle = world.get::<Jiggle>(entity).expect("listed").clone();
    for root in (jiggle.chains.iter()).filter_map(|chain| nodes.get(&model::key(&chain.bone))) {
        bones::hold_tree(world, *root);
    }
    let body = pieces::body(world, id, entity, 1.0).pieces.into_iter();
    let nodes = model::live_nodes(world, id, entity);
    let node = |chain: &Chain| nodes.get(&model::key(&chain.bone))?.whole();
    let roots: Vec<Option<Entity>> = jiggle.chains.iter().map(node).collect();
    let own = |bone: &Entity| world.get::<Transform>(*bone).map(|place| place.translation);
    let mut links: Vec<Link> = Vec::new();
    for (chain, root) in roots.iter().enumerate() {
        let mut left: Vec<Entity> = root.iter().copied().collect();
        while let Some(bone) = left.pop() {
            let below = world.get::<Children>(bone).into_iter().flatten().copied();
            let mut below: Vec<Entity> = below
                .filter(|child| nodes.values().any(|node| *node == Found::There(*child)))
                .collect();
            below.sort_unstable_by_key(|bone| world.get::<SceneId>(*bone).map(|id| id.0));
            // It goes to where the next one begins. The last is as long as the one before it, and as straight.
            let tip = below.first().and_then(own);
            let tip = tip.or_else(|| own(&bone).filter(|_| Some(bone) != *root));
            links.push(Link {
                bone,
                chain,
                tip: tip.unwrap_or(Vec3::Y * LONE),
                now: None,
                turn: Quat::IDENTITY,
            });
            left.extend(
                below
                    .into_iter()
                    .filter(|bone| !roots.contains(&Some(*bone))),
            );
        }
    }
    // A chain may begin below another, which swings first.
    let deep = |link: &Link| {
        let above = |bone: &Entity| world.get::<ChildOf>(*bone).map(ChildOf::parent);
        std::iter::successors(Some(link.bone), above).count()
    };
    links.sort_by_key(deep);
    let body = body.map(|piece| (piece.bone, piece.form));
    Swinging {
        roots: (jiggle.chains.iter().map(|chain| chain.bone.clone())).collect(),
        body: body
            .filter(|(bone, _)| links.iter().all(|link| link.bone != *bone))
            .collect(),
        links,
        ..default()
    }
}

/// How far a point is outside of a form, and the way out.
fn outside(form: &Collider, at: Isometry3d, point: Vec3) -> (f32, Vec3) {
    let (surface, is_inside) = form.project_point(at.translation.into(), at.rotation, point, false);
    let away = point - surface;
    let sign = if is_inside { -1.0 } else { 1.0 };
    (away.length() * sign, away.normalize_or_zero() * sign)
}

/// Where a bone is, by what those above it that have swung already are now.
fn placed(world: &World, bone: Entity, swung: &[(Entity, GlobalTransform)]) -> GlobalTransform {
    let mut place = GlobalTransform::IDENTITY;
    let mut above = Some(bone);
    while let Some(entity) = above {
        if let Some((_, whole)) = swung.iter().find(|(bone, _)| *bone == entity) {
            return *whole * place;
        }
        place = world.get::<Transform>(entity).copied().unwrap_or_default() * place;
        above = world.get::<ChildOf>(entity).map(ChildOf::parent);
    }
    place
}

impl Job {
    fn work(&mut self, world: &World, space: &SpatialQuery) {
        let chains = &world.get::<Jiggle>(self.entity).expect("listed").chains;
        let step = world.resource::<Time>().delta_secs();
        let down = world.resource::<Gravity>().0;
        let is_other = feet::others(world, self.entity);
        let Swinging {
            links,
            body,
            seen: known,
            still,
            ..
        } = &mut self.swinging;
        let body: Vec<(&Collider, Isometry3d)> = (body.iter())
            .map(|(bone, form)| (form, place(world, *bone).to_isometry()))
            .collect();
        // Hair begins inside of a head: a bone keeps as far from the body as the animation has it, and no farther.
        let mut rooms: Vec<Vec<f32>> = Vec::new();
        let mut before: Vec<(Entity, GlobalTransform)> = Vec::new();
        // Two points of each, as it may only have turned.
        let ends = |(_, at): &(&Collider, Isometry3d)| [Vec3::ZERO, Vec3::ONE].map(|end| *at * end);
        let mut seen: Vec<Vec3> = body.iter().flat_map(ends).collect();
        for link in links.iter() {
            let place = placed(world, link.bone, &before);
            before.push((link.bone, place));
            let end = place.transform_point(link.tip);
            let radius = chains[link.chain].radius;
            let far = |(form, at): &(&Collider, Isometry3d)| outside(form, *at, end).0.min(radius);
            rooms.push(body.iter().map(far).collect());
            seen.extend([place.translation(), end]);
        }
        let mut both = seen.iter().zip(&*known);
        let is_same = seen.len() == known.len() && both.all(|(a, b)| a.distance(*b) < STILL);
        *known = seen;
        let is_slow = |link: &Link| {
            link.now
                .is_some_and(|now| now.velocity.length() * step < STILL)
        };
        *still = match is_same && links.iter().all(is_slow) {
            true => *still + 1,
            false => 0,
        };
        let turned = |link: &Link| {
            let own = world.get::<Transform>(link.bone).copied();
            let own = own.unwrap_or_default().rotation;
            (link.bone, (own * link.turn).normalize())
        };
        if *still > REST && !still.is_multiple_of(REST) {
            self.turned = links.iter().map(turned).collect();
            return;
        }
        let mut swung: Vec<(Entity, GlobalTransform)> = Vec::new();
        for (link, room) in links.iter_mut().zip(rooms) {
            let chain = &chains[link.chain];
            // Those above it have swung already.
            let bone = placed(world, link.bone, &swung);
            let (from, aim) = (bone.translation(), bone.transform_point(link.tip));
            let Ok((way, long)) = Dir3::new_and_length(aim - from) else {
                continue;
            };
            let still = |at| Swing {
                at,
                velocity: Vec3::ZERO,
                aim,
            };
            let before = match link.now {
                None => still(aim),
                Some(now) if now.aim.distance(aim) > LEAP => still(now.at + aim - now.aim),
                Some(now) => now,
            };
            let pull = (TAU * chain.swings).powi(2);
            let falls = down * chain.gravity;
            // By how fast it swings, as a spring and a pendulum together.
            let drag = 2.0 * chain.damping * (pull + falls.length() / long).sqrt();
            let lead = ((aim - before.aim) / step).clamp_length_max(FAST);
            // By the forces at the end of the tick, so that no spring is too stiff.
            let force = pull * (aim - before.at) + drag * lead + falls;
            let velocity =
                (before.velocity + force * step) / (1.0 + drag * step + pull * step * step);
            let mut at = before.at + velocity * step;
            for _ in 0..TRIES {
                for ((form, place), room) in body.iter().zip(&room) {
                    let (far, out) = outside(form, *place, at);
                    at += out * (room - far).max(0.0);
                }
                if let Ok((way, far)) = Dir3::new_and_length(at - from) {
                    let far = far + chain.radius;
                    let filter = SpatialQueryFilter::default();
                    let hit = space.cast_ray_predicate(from, way, far, true, &filter, &is_other);
                    // One that begins inside of something tells nothing.
                    if let Some(hit) = hit.filter(|hit| hit.distance > 0.0) {
                        at += hit.normal * (far - hit.distance) * -way.dot(hit.normal);
                    }
                }
                at = from + (at - from).normalize_or(*way) * long;
            }
            let turn = Quat::from_rotation_arc(*way, (at - from) / long);
            let turn = Quat::IDENTITY.rotate_towards(turn, chain.bend.to_radians());
            let at = from + turn * *way * long;
            link.now = Some(Swing {
                at,
                velocity: (at - before.at) / step,
                aim,
            });
            // The same turn, told as the bone sees it.
            let (_, now, _) = bone.to_scale_rotation_translation();
            link.turn = (now.inverse() * turn * now).normalize();
            self.turned.push(turned(link));
            swung.push((link.bone, bone * Transform::from_rotation(link.turn)));
        }
    }
}
