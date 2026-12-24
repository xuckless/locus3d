//! Ragdolls: a model whose bones become bodies while something is stronger than its animation. The bodies are made when
//! they are needed, beside the bones and not on them, and the bones are shown where the bodies are at the end of each tick.
//! What it is doing is one state, and `next` has all ways from one to another that the engine takes by itself.

mod muscles;
pub mod pieces;

use avian3d::dynamics::solver::islands::WakeBody;
use avian3d::prelude::*;
use bevy::ecs::system::{SystemParam, SystemState};
use bevy::prelude::*;
use locus_protocol::{Components, Id};
use serde_json::Value;

use crate::animation::ease;
use crate::bones::Found;
use crate::cameras::place;
use crate::character::{self, Character, Stance, Steer};
use crate::ids::SceneId;
use crate::instance::Templates;
use crate::{TICK_HZ, feet, follow, model, signal};
use pieces::Body;

/// Lets the entity's `Model` be hit, fall and get up while the game runs. Its bones that have a `Solid`, with their `Mass`
/// and `Joint`, become bodies; Rigify's and CloudRig's human rigs need none, theirs are worked out. Below a `Character`
/// that stops walking while it lies, and goes along. Its signals are "recovered", "fell", "rested" when it lies still,
/// "stood", and "struck" with the `bone` that came against something, the `place`, and the `speed`.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Ragdoll {
    /// What it does. Set it to have it do something else.
    pub state: RagdollState,
    /// How strong it is, where 1 is a human.
    pub strength: f32,
    /// What all of it weighs, in kilograms, shared out over the bones that have no `Mass`.
    pub mass: f32,
    /// How far the hips can be pushed from their place, in metres, before it falls.
    pub balance: f32,
    /// Something hits it, once. It is none again when it was felt.
    pub hit: Option<Blow>,
}

impl Default for Ragdoll {
    fn default() -> Self {
        Self {
            state: RagdollState::default(),
            strength: 1.0,
            mass: 70.0,
            balance: 0.35,
            hit: None,
        }
    }
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum RagdollState {
    /// It moves as it is animated, and costs next to nothing. A hit has it `Driven` until it has recovered.
    #[default]
    Animated,
    /// It follows the animation by its muscles and gives way to what pushes it. Pushed too far it falls: `Limp`. A second
    /// after a hit it is `Animated`.
    Driven,
    /// It falls and lies.
    Limp,
    /// From where it lies back to its feet, and then `Animated`.
    GettingUp,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Blow {
    /// The bone, by its name. Empty: the one that is the nearest to `at`.
    pub bone: String,
    /// How hard and which way, in newton seconds along the axes of the world. A punch has 20 to 60.
    pub impulse: Vec3,
    /// Where, in the world. None: in the middle of the bone.
    pub at: Option<Vec3>,
}

/// On an entity with a `Character` whose model lies: it does not walk.
#[derive(Component)]
pub struct Fallen;

/// The bodies that are the entity's own while it is not animated.
#[derive(Component)]
pub struct Limbs(pub Vec<Entity>);

/// On each of those.
#[derive(Component)]
pub struct Limb {
    pub bone: Entity,
    /// The entity with the `Ragdoll`.
    pub of: Entity,
    is_core: bool,
    /// No muscle leads it.
    is_limp: bool,
}

/// Where a bone is and how fast it gets on.
#[derive(Clone, Copy, Default)]
struct Goal {
    at: Isometry3d,
    velocity: Vec3,
    spin: Vec3,
}

/// All that a ragdoll goes on from.
#[derive(Component, Default)]
struct Puppet {
    body: Body,
    state: RagdollState,
    /// In this state.
    ticks: u32,
    /// How long it has been still.
    calm: u32,
    /// How much longer a hit weakens it.
    stun: u32,
    strength: f32,
    /// What the pieces were made to weigh together.
    mass: f32,
    /// Those of the pieces, and what holds them together; none while it is animated.
    bodies: Vec<Entity>,
    joints: Vec<Entity>,
    /// Where the animation has each piece, and where it is seen.
    target: Vec<Goal>,
    shown: Vec<Goal>,
    /// Which piece, how hard, and where.
    hits: Vec<(usize, Vec3, Vec3)>,
    /// Where the pieces were when this state began.
    lay: Vec<Isometry3d>,
    /// The same as the one above sees it, and the hips as the entity: what the next state begins with.
    left: Vec<Isometry3d>,
    /// The `Character` that it is of.
    walker: Option<Entity>,
}

/// Moves what ragdolls remember of the world.
pub fn move_by(world: &mut World, by: Vec3) {
    for mut puppet in world.query::<&mut Puppet>().iter_mut(world) {
        let Puppet {
            target,
            shown,
            hits,
            lay,
            ..
        } = &mut *puppet;
        let goals = target.iter_mut().chain(shown).map(|goal| &mut goal.at);
        for place in goals.chain(lay) {
            place.translation += Vec3A::from(by);
        }
        for (.., at) in hits {
            *at += by;
        }
    }
}

enum Event {
    Hit,
    /// It has got over that.
    Recovered,
    /// The hips are too far from their place.
    Fallen,
    Risen,
}

fn next(state: RagdollState, event: Event) -> RagdollState {
    use RagdollState::*;
    match (state, event) {
        (Animated, Event::Hit) => Driven,
        (Driven, Event::Recovered) => Animated,
        (Driven | GettingUp, Event::Fallen) => Limp,
        (GettingUp, Event::Risen) => Animated,
        (state, _) => state,
    }
}

/// In seconds.
const RISE: f32 = 2.6;
const FADE: f32 = 0.35;
/// For so long after a hit it is weaker, at first by this share: it gives way and then pulls itself together.
const STUN: f32 = 1.0;
const STUNNED: f32 = 0.85;
/// It lies still when nothing went faster than this for so long, in metres, radians and seconds.
const STILL: [f32; 2] = [0.15, 0.8];
const CALM: f32 = 0.5;
/// After each of these seconds down, as much again counts as still.
const CREEP: f32 = 3.0;

fn ticks(seconds: f32) -> u32 {
    (seconds * TICK_HZ as f32).round() as u32
}

/// From 0 to 1 with a slow beginning and end.
fn smooth(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

pub fn check_ragdoll(ragdoll: &mut Ragdoll) -> Result<(), String> {
    (ragdoll.strength >= 0.0 && ragdoll.mass > 0.0 && ragdoll.balance > 0.0)
        .then_some(())
        .ok_or("a ragdoll's mass and balance are above zero, and its strength is 0 or more".into())
}

/// Refuses a model that nothing can be made from.
pub fn check(templates: &Templates, components: &Components) -> Result<(), String> {
    let path = components.get("Model").and_then(Value::as_str);
    let file = path.map(model::name_of).unwrap_or_default();
    // None yet: someone is about to choose it.
    if components.get("Ragdoll").is_none() || templates.clips(&file).is_none() {
        return Ok(());
    }
    let is_known = pieces::rig(|name| templates.has_node(&file, model::key(name))).is_some();
    match is_known || templates.having(&file, "Solid") > 1 {
        true => Ok(()),
        false => Err(format!(
            "a Ragdoll is made from the bones of a human rig of Rigify or CloudRig, or from the bones that have a Solid, and the Model of its entity has neither; it has {:?}",
            templates.node_names(&file)
        )),
    }
}

pub fn plugin(app: &mut App) {
    app.add_plugins(muscles::plugin)
        .add_systems(
            FixedPostUpdate,
            (
                lead.before(character::crouch),
                show.after(feet::plant).before(follow::follow),
            ),
        )
        .add_observer(|gone: On<Remove<Ragdoll>>, mut commands: Commands| {
            commands.entity(gone.entity).try_remove::<Puppet>();
        })
        .add_observer(
            |gone: On<Remove<Puppet>>, puppets: Query<&Puppet>, mut commands: Commands| {
                if let Ok(puppet) = puppets.get(gone.entity) {
                    for entity in puppet.bodies.iter().chain(&puppet.joints) {
                        commands.entity(*entity).try_despawn();
                    }
                    if let Some(walker) = puppet.walker {
                        (commands.entity(walker)).try_remove::<(Fallen, Limbs, ColliderDisabled)>();
                    }
                }
            },
        );
}

/// Lets the pieces of a ragdoll be inside of what they are pieces of.
#[derive(SystemParam)]
pub struct Own<'w, 's> {
    limbs: Query<'w, 's, &'static Limb>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl CollisionHooks for Own<'_, '_> {
    fn filter_pairs(&self, one: Entity, two: Entity, _: &mut Commands) -> bool {
        let line = |entity: Entity| {
            std::iter::successors(Some(entity), |entity| {
                self.parents.get(*entity).ok().map(ChildOf::parent)
            })
        };
        let is_other = |of: Entity, body: Entity| {
            line(body).all(|above| above != of) && line(of).all(|above| above != body)
        };
        match (self.limbs.get(one), self.limbs.get(two)) {
            (Ok(one), Ok(two)) => one.of != two.of || !(one.is_core && two.is_core),
            (Ok(limb), Err(_)) => is_other(limb.of, two),
            (Err(_), Ok(limb)) => is_other(limb.of, one),
            (Err(_), Err(_)) => true,
        }
    }

    /// While muscles lead them, limbs pass each other as they are animated, where these thicker ones would catch.
    fn modify_contacts(&self, contacts: &mut ContactPair, _: &mut Commands) -> bool {
        let pair = [contacts.collider1, contacts.collider2].map(|one| self.limbs.get(one));
        !matches!(pair, [Ok(one), Ok(two)] if one.of == two.of && !one.is_limp)
    }
}

/// Every ragdoll, lowest id first.
fn all(world: &mut World) -> Vec<(Id, Entity)> {
    let mut all = world.query_filtered::<(&SceneId, Entity), With<Ragdoll>>();
    let mut all: Vec<_> = all.iter(world).map(|(id, entity)| (id.0, entity)).collect();
    all.sort_unstable_by_key(|(id, _)| *id);
    all
}

/// Before the characters walk: takes what was asked for, and goes from one state to the next.
fn lead(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    /// Of Avian. While a ragdoll moves, more: with less it trembles on the ground (`spikes/ragdoll`).
    const SUBSTEPS: [u32; 2] = [6, 12];
    let mut moves = false;
    for (id, entity) in all(world) {
        let mass = world.get::<Ragdoll>(entity).expect("listed").mass;
        let is_whole = world.get::<Puppet>(entity).is_some_and(|puppet| {
            let mut bones = puppet.body.pieces.iter().map(|piece| piece.bone);
            puppet.mass == mass && bones.all(|bone| world.get_entity(bone).is_ok())
        });
        if !is_whole {
            let body = pieces::body(world, id, entity, mass);
            if body.pieces.len() < 2 {
                // Its model is not there yet, or `check` has refused it.
                world.entity_mut(entity).remove::<Puppet>();
                continue;
            }
            let shown = seen(world, &body, &[]);
            let walker = character::above(world, entity);
            world.entity_mut(entity).remove::<Puppet>().insert(Puppet {
                target: shown.clone(),
                shown,
                body,
                mass,
                walker,
                ..default()
            });
        }
        let mut puppet = world.get_mut::<Puppet>(entity).expect("made above");
        let mut puppet = std::mem::take(&mut *puppet);
        let mut given = world.get_mut::<Ragdoll>(entity).expect("listed");
        let stunned = smooth(puppet.stun as f32 / ticks(STUN) as f32);
        puppet.strength = given.strength * (1.0 - STUNNED * stunned);
        let hit = given.hit.take();
        let mut wanted = given.state;
        let mut event = (puppet.stun == 1).then_some(Event::Recovered);
        puppet.stun = puppet.stun.saturating_sub(1);
        if let Some(hit) = hit {
            match struck(world, id, entity, &puppet, &hit) {
                Ok(hit) => {
                    puppet.hits.push(hit);
                    puppet.stun = ticks(STUN);
                    event = Some(Event::Hit);
                }
                Err(text) => signal::tell(world, text),
            }
        }
        if let Some(event) = event {
            let state = next(wanted, event);
            if (wanted, state) == (RagdollState::Driven, RagdollState::Animated) {
                signal::emit(world, id, "recovered", |_| Value::Null).expect("it is in the scene");
            }
            wanted = state;
            (world.get_mut::<Ragdoll>(entity).expect("listed")).state = state;
        }
        if wanted != puppet.state {
            change(world, space, entity, &mut puppet, wanted);
        }
        puppet.ticks += 1;
        if !puppet.hits.is_empty() {
            wake(world, &puppet);
        }
        if puppet.state == RagdollState::GettingUp
            && let Some(mut steer) =
                (puppet.walker).and_then(|walker| world.get_mut::<Steer>(walker))
        {
            *steer = Steer {
                heading: steer.heading,
                ..default()
            };
        }
        moves |= (puppet.bodies.iter()).any(|body| world.get::<Sleeping>(*body).is_none());
        *world.get_mut::<Puppet>(entity).expect("made above") = puppet;
    }
    world.insert_resource(SubstepCount(SUBSTEPS[usize::from(moves)]));
}

fn wake(world: &mut World, puppet: &Puppet) {
    for body in &puppet.bodies {
        if world.get::<Sleeping>(*body).is_some() {
            WakeBody(*body)
                .apply(world)
                .expect("it sleeps on an island");
        }
    }
}

/// The piece that a hit meets, and where.
fn struck(
    world: &World,
    id: Id,
    entity: Entity,
    puppet: &Puppet,
    hit: &Blow,
) -> Result<(usize, Vec3, Vec3), String> {
    let pieces = &puppet.body.pieces;
    let middle = |piece: usize| puppet.shown[piece].at * pieces[piece].form.center_of_mass();
    let piece = if hit.bone.is_empty() {
        let at = hit.at.ok_or("a hit needs a bone or a place")?;
        let far = |piece: &usize| middle(*piece).distance_squared(at);
        (0..pieces.len()).min_by(|one, two| far(one).total_cmp(&far(two)))
    } else {
        let bone = model::nodes_of(world, id, entity)
            .get(&model::key(&hit.bone))
            .copied();
        let line = std::iter::successors(bone, |bone: &Found| bone.above(world));
        let is = |bone: Found| move |piece: &pieces::Piece| Found::There(piece.bone) == bone;
        let mut found = line.map(|bone| pieces.iter().position(is(bone)));
        found.find_map(|piece| piece)
    };
    let piece = piece.ok_or_else(|| {
        format!(
            "the ragdoll {} was hit on {:?}, which is no bone of a body",
            id.0, hit.bone
        )
    })?;
    Ok((piece, hit.impulse, hit.at.unwrap_or_else(|| middle(piece))))
}

fn change(
    world: &mut World,
    space: &mut SystemState<SpatialQuery>,
    entity: Entity,
    puppet: &mut Puppet,
    state: RagdollState,
) {
    use RagdollState::*;
    if puppet.state == Animated {
        embody(world, entity, puppet);
    }
    wake(world, puppet);
    if let Some(mut walker) = puppet
        .walker
        .and_then(|walker| world.get_entity_mut(walker).ok())
    {
        match state {
            Limp => {
                walker.insert((Fallen, ColliderDisabled, LinearVelocity::ZERO));
                if let Some(mut stance) = walker.get_mut::<Stance>() {
                    stance.velocity = Vec3::ZERO;
                }
            }
            Animated | Driven | GettingUp => {
                walker.remove::<(Fallen, ColliderDisabled)>();
            }
        }
    }
    match state {
        GettingUp => {
            let (up, front) = sides(puppet);
            // On its back it sits up towards its feet, and from its front it looks where the head was.
            let ahead = if front.y > 0.0 { -up } else { up };
            let ahead = ahead
                .with_y(0.0)
                .normalize_or(front.with_y(0.0).normalize_or(Vec3::NEG_Z));
            go_along(world, space, entity, puppet, Some(ahead));
            puppet.target = seen(world, &puppet.body, &[]);
        }
        Animated => {
            for entity in puppet.bodies.drain(..).chain(puppet.joints.drain(..)) {
                world.despawn(entity);
            }
            if let Some(walker) = puppet.walker {
                world.entity_mut(walker).remove::<Limbs>();
            }
        }
        Driven | Limp => {}
    }
    let base = place(world, entity).to_isometry();
    puppet.lay = puppet.shown.iter().map(|shown| shown.at).collect();
    puppet.left = (puppet.body.pieces.iter().zip(&puppet.lay))
        .map(|(piece, at)| {
            piece
                .above
                .map_or(base, |above| puppet.lay[above])
                .inverse()
                * *at
        })
        .collect();
    for body in &puppet.bodies {
        (world.get_mut::<Limb>(*body).expect("it is one")).is_limp = state == Limp;
    }
    puppet.state = state;
    puppet.ticks = 0;
    puppet.calm = 0;
}

/// Where the hips have the head and the front.
fn sides(puppet: &Puppet) -> (Vec3, Vec3) {
    let turn = puppet.shown[0].at.rotation * puppet.body.pieces[0].joint[1];
    (turn * Vec3::Y, turn * Vec3::Z)
}

/// Makes the bodies where the bones are seen, as fast as those go.
fn embody(world: &mut World, entity: Entity, puppet: &mut Puppet) {
    for (piece, shown) in puppet.body.pieces.iter().zip(&puppet.shown) {
        let whole = piece.form.mass_properties(1.0).mass;
        let out = shown.at.rotation * piece.form.center_of_mass();
        let body = world.spawn((
            Limb {
                bone: piece.bone,
                of: entity,
                is_core: piece.is_core,
                is_limp: false,
            },
            RigidBody::Dynamic,
            piece.form.clone(),
            ColliderDensity(piece.mass / whole),
            Friction::new(0.8),
            // A fast one is stopped at what it would go through. Among kinematic bodies that would be the `Character` that
            // it is of, which `Own` has no say in.
            SweptCcd::new().with_filter(CcdFilter::STATIC),
            ActiveCollisionHooks::FILTER_PAIRS | ActiveCollisionHooks::MODIFY_CONTACTS,
            Transform::from_isometry(shown.at),
            Position(shown.at.translation.into()),
            Rotation(shown.at.rotation),
            LinearVelocity(shown.velocity + shown.spin.cross(out)),
            AngularVelocity(shown.spin),
        ));
        puppet.bodies.push(body.id());
    }
    for (index, piece) in puppet.body.pieces.iter().enumerate() {
        let Some(above) = piece.above else {
            continue;
        };
        let bodies = [puppet.bodies[above], puppet.bodies[index]];
        let [upper, lower] = [above, index].map(|index| puppet.shown[index].at);
        let joint = world.spawn((
            SphericalJoint::new(bodies[0], bodies[1])
                .with_local_anchor1((upper.inverse() * lower).translation.into())
                .with_local_anchor2(Vec3::ZERO),
            JointCollisionDisabled,
        ));
        puppet.joints.push(joint.id());
    }
    if let Some(walker) = puppet.walker {
        world
            .entity_mut(walker)
            .insert(Limbs(puppet.bodies.clone()));
    }
}

/// Where the bones of the pieces are now, and how fast that is from where they were.
fn seen(world: &World, body: &Body, before: &[Goal]) -> Vec<Goal> {
    let at = body
        .pieces
        .iter()
        .map(|piece| place(world, piece.bone).to_isometry());
    goals(at, before)
}

fn goals(now: impl Iterator<Item = Isometry3d>, before: &[Goal]) -> Vec<Goal> {
    /// Farther than that in a tick it was put there, in metres.
    const FAR: f32 = 0.5;
    let goal = |(index, at): (usize, Isometry3d)| {
        let from = before.get(index).map_or(at, |before| before.at);
        let went = Vec3::from(at.translation - from.translation);
        if went.length() > FAR {
            return Goal { at, ..default() };
        }
        let turn = at.rotation * from.rotation.inverse();
        let turn = if turn.w < 0.0 { -turn } else { turn };
        Goal {
            at,
            velocity: went * TICK_HZ as f32,
            spin: turn.to_scaled_axis() * TICK_HZ as f32,
        }
    };
    now.enumerate().map(goal).collect()
}

/// Puts the entity, or the `Character` that it is of, on the ground below the hips.
fn go_along(
    world: &mut World,
    space: &mut SystemState<SpatialQuery>,
    entity: Entity,
    puppet: &Puppet,
    ahead: Option<Vec3>,
) {
    /// From how far above the hips it looks for the ground, and how far down, in metres.
    const REACH: [f32; 2] = [0.3, 3.0];
    let base = puppet.walker.unwrap_or(entity);
    let hips = Vec3::from(puppet.shown[0].at.translation);
    if let Some(ahead) = ahead
        && let Some(mut base) = world.get_mut::<Transform>(base)
    {
        base.rotation = Quat::from_rotation_y(f32::atan2(-ahead.x, -ahead.z));
    }
    let own = character::others(world, base);
    let is_ground = |collider: Entity| {
        world.get::<Sensor>(collider).is_none() && world.get::<Limb>(collider).is_none()
    };
    let ground = space.get(world).ok().and_then(|space| {
        let from = hips + Vec3::Y * REACH[0];
        space.cast_ray_predicate(from, Dir3::NEG_Y, REACH[1], true, &own, &is_ground)
    });
    let ground = ground.map_or(hips.y, |hit| hips.y + REACH[0] - hit.distance);
    let went = hips.with_y(ground) - place(world, entity).translation();
    let mut base = world.entity_mut(base);
    let mut at = base.get_mut::<Transform>().expect("comes with a model");
    at.translation += went;
    let at = *at;
    if base.contains::<Character>() {
        base.insert((Position(at.translation), Rotation(at.rotation)));
    }
}

fn mix(from: Isometry3d, to: Isometry3d, part: f32) -> Isometry3d {
    Isometry3d::new(
        from.translation.lerp(to.translation, part),
        from.rotation.slerp(to.rotation, part),
    )
}

/// The pieces on the way from how they were when the state began to where they should be, each joint by itself.
fn blend(puppet: &Puppet, base: Isometry3d, to: &[Isometry3d], part: f32) -> Vec<Isometry3d> {
    let mut now: Vec<Isometry3d> = Vec::new();
    for ((piece, aim), left) in puppet.body.pieces.iter().zip(to).zip(&puppet.left) {
        let [before, after] =
            [&now[..], to].map(|all| piece.above.map_or(base, |above| all[above]));
        now.push(before * mix(*left, after.inverse() * *aim, part));
    }
    now
}

/// The way from lying to standing: the hips go over the feet, deep down, and then up, with the back bent forward and the
/// legs under it. The bodies follow as their muscles and the ground let them.
fn rise(puppet: &Puppet, target: &mut [Isometry3d], base: Isometry3d) {
    /// How long the first part takes, and when the second begins; as shares of the whole.
    const PARTS: [f32; 2] = [0.45, 0.35];
    /// When the feet begin to come under it, and when they are there.
    const FEET: [f32; 2] = [0.1, 0.5];
    /// In a squat: how high the hips are over the ankles, and how far behind, in lengths of the leg, and how far the back
    /// is bent.
    const LOW: f32 = 0.45;
    const BEHIND: f32 = 0.22;
    const LEAN: f32 = 0.6;
    let part = puppet.ticks as f32 / ticks(RISE) as f32;
    let gathered = smooth(part / PARTS[0]);
    let up = smooth((part - PARTS[1]) / (1.0 - PARTS[1]));
    let ahead = base.rotation * Vec3::NEG_Z;
    let stands = target[0];
    let point = |at: &Isometry3d| Vec3::from(at.translation);
    let mut low = stands;
    if let Some([thigh, shin, foot]) = puppet.body.legs.first().copied() {
        let [hip, knee, ankle] = [thigh, shin, foot].map(|piece| point(&target[piece]));
        let long = hip.distance(knee) + knee.distance(ankle);
        low.translation.y += ankle.y + LOW * long - hip.y;
        low.translation -= Vec3A::from(ahead * BEHIND * long);
        low.rotation = Quat::from_axis_angle(Vec3::Y.cross(ahead).normalize(), LEAN) * low.rotation;
    }
    let hips = mix(mix(puppet.lay[0], low, gathered), stands, up);
    // They come under it from where they lie.
    let drawn = smooth((part - FEET[0]) / (FEET[1] - FEET[0]));
    let feet: Vec<Isometry3d> = (puppet.body.legs.iter())
        .map(|[.., foot]| mix(puppet.lay[*foot], target[*foot], drawn))
        .collect();
    // The arms and the back take their time.
    let posed = blend(puppet, base, target, gathered);
    let moved = hips * posed[0].inverse();
    for (at, posed) in target.iter_mut().zip(posed) {
        *at = moved * posed;
    }
    for ([thigh, shin, foot], stood) in puppet.body.legs.iter().zip(feet) {
        let [hip, knee, ankle] = [*thigh, *shin, *foot].map(|piece| point(&target[piece]));
        let (upper, lower) = (knee - hip, ankle - knee);
        let bent = feet::knee(hip, knee, ankle, point(&stood), ahead);
        let Some(goal) = bent else { continue };
        let to = (point(&stood) - goal).normalize_or(lower.normalize());
        let along = (goal - hip).normalize();
        let first = Quat::from_rotation_arc(upper.normalize(), along);
        // The thigh rolls until its knee bends that way, the more so the more it is bent.
        let [above, below] = puppet.body.pieces[*shin].joint;
        let bends = along.cross(to);
        let axis = first * target[*thigh].rotation * above * Vec3::X;
        let roll = angle(axis, bends, along) * smooth(bends.length() / 0.3);
        let turned = Quat::from_axis_angle(along, roll) * first * target[*thigh].rotation;
        let bent = Quat::from_rotation_x(along.angle_between(to));
        target[*thigh].rotation = turned;
        target[*shin].rotation = turned * above * bent * below.inverse();
        target[*shin].translation = goal.into();
        target[*foot] = stood;
    }
}

/// From one way to another about an axis, in radians.
fn angle(from: Vec3, to: Vec3, axis: Vec3) -> f32 {
    f32::atan2(
        axis.dot(from.cross(to)),
        from.reject_from_normalized(axis).dot(to),
    )
}

/// After the physics and the feet: sees what the bodies did, and shows the bones there.
pub fn show(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    for (id, entity) in all(world) {
        let Some(mut puppet) = world.get_mut::<Puppet>(entity) else {
            continue;
        };
        let mut puppet = std::mem::take(&mut *puppet);
        if let Some(told) = follow_bodies(world, space, entity, &mut puppet) {
            signal::emit(world, id, told, |_| Value::Null).expect("it is in the scene");
        }
        if let Some(mut place) = world.get_mut::<Puppet>(entity) {
            *place = puppet;
        }
    }
}

/// Gives the signal that it leads to.
fn follow_bodies(
    world: &mut World,
    space: &mut SystemState<SpatialQuery>,
    entity: Entity,
    puppet: &mut Puppet,
) -> Option<&'static str> {
    use RagdollState::*;
    let base = place(world, entity);
    let pieces = &puppet.body.pieces;
    let mut target: Vec<Isometry3d> = (pieces.iter())
        .map(|piece| place(world, piece.bone).to_isometry())
        .collect();
    if puppet.state == GettingUp {
        rise(puppet, &mut target, base.to_isometry());
    }
    puppet.target = goals(target.into_iter(), &puppet.target);

    let bodies: Vec<Isometry3d> = (puppet.bodies.iter())
        .filter_map(|body| {
            let at = world.get::<Position>(*body)?.0;
            Some(Isometry3d::new(at, world.get::<Rotation>(*body)?.0))
        })
        .collect();
    let mut told = None;
    let mut event = None;
    let back = smooth(puppet.ticks as f32 / ticks(FADE) as f32);
    let now = match puppet.state {
        Animated if puppet.left.is_empty() || back >= 1.0 => {
            puppet.left.clear();
            // As it is animated: there is nothing to move.
            puppet.shown = puppet.target.clone();
            return None;
        }
        Animated => {
            let aims: Vec<Isometry3d> = puppet.target.iter().map(|goal| goal.at).collect();
            blend(puppet, base.to_isometry(), &aims, back)
        }
        Driven | Limp | GettingUp => bodies,
    };
    let astray = now[0].translation.distance(puppet.target[0].at.translation);
    let balance = world.get::<Ragdoll>(entity).expect("listed").balance;
    match puppet.state {
        // Getting up it is weak for a while and may lag behind, but not that far.
        Driven if astray > balance => event = Some((Event::Fallen, "fell")),
        GettingUp if astray > 2.0 * balance => event = Some((Event::Fallen, "fell")),
        GettingUp if puppet.ticks >= ticks(RISE) => event = Some((Event::Risen, "stood")),
        Limp => {
            // Once it lies still, a tremble is no move, and what creeps on for long is as good as still.
            let most = if puppet.calm < ticks(CALM) {
                1.0 + puppet.ticks as f32 / ticks(CREEP) as f32
            } else {
                4.0
            };
            // By what is seen: what a joint and the ground push against each other has a speed, and goes nowhere.
            let is_still = (now.iter()).zip(&puppet.shown).all(|(now, before)| {
                let went = now.translation.distance(before.at.translation);
                let turned = now.rotation.angle_between(before.at.rotation);
                went * TICK_HZ as f32 <= STILL[0] * most
                    && turned * TICK_HZ as f32 <= STILL[1] * most
            });
            puppet.calm = if is_still { puppet.calm + 1 } else { 0 };
            told = (puppet.calm == ticks(CALM)).then_some("rested");
        }
        Animated | Driven | GettingUp => {}
    }
    // It sleeps when it lies still, and only then.
    let sleeps = if puppet.calm >= ticks(CALM) {
        f32::MAX
    } else {
        -1.0
    };
    for body in &puppet.bodies {
        if let Some(mut threshold) = world.get_mut::<SleepThreshold>(*body) {
            threshold.set_if_neq(SleepThreshold {
                linear: sleeps,
                angular: sleeps,
            });
        }
    }
    puppet.shown = goals(now.into_iter(), &puppet.shown);
    if puppet.state == Limp {
        go_along(world, space, entity, puppet, None);
    }
    if let Some((event, signal)) = event {
        let mut given = world.get_mut::<Ragdoll>(entity).expect("listed");
        given.state = next(given.state, event);
        told = Some(signal);
    }

    let bones: Vec<Entity> = puppet.body.pieces.iter().map(|piece| piece.bone).collect();
    feet::remember(world, entity, &bones);
    for (index, (bone, shown)) in bones.iter().zip(&puppet.shown).enumerate() {
        let above = world.get::<ChildOf>(*bone).map(ChildOf::parent);
        let above = above.map_or(GlobalTransform::IDENTITY, |above| place(world, above));
        if let Some(mut local) = world.get_mut::<Transform>(*bone) {
            local.rotation = (above.rotation().inverse() * shown.at.rotation).normalize();
            // The others are where the bones between have them, so that no limb gets longer.
            if index == 0 {
                let inside = above.affine().inverse();
                local.translation = inside.transform_point3(shown.at.translation.into());
            }
        }
        ease(world, *bone);
    }
    told
}
