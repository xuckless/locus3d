//! A body that walks: it goes where its `Steer` says, by the rules of its `Character`, and its `Stance` holds all of its
//! state. It is kinematic: swept through the world by Avian's move-and-slide, not pushed about by forces.
//!
//! Steps, the hold to the ground and the ride on a platform are after bevy_ahoy 0.3.0 (src/kcc.rs, src/dynamics.rs;
//! https://github.com/janhohenheim/bevy_ahoy, MIT or Apache-2.0).

use avian3d::character_controller::move_and_slide::{DepenetrationConfig, MoveHitData};
use avian3d::prelude::*;
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy::tasks::{ComputeTaskPool, ParallelSlice};

use crate::TICK_HZ;
use crate::cameras::{place, put};
use crate::ids::{Ids, SceneId, owner};
use crate::ragdoll::{Fallen, Limbs};
use crate::shape::{self, Solid};

/// How far it stays from everything, in metres. Avian's sweeps need some room.
const SKIN: f32 = 0.01;
/// As far as this above the ground it stands on it.
const NEAR: f32 = 0.03;
const TICK: f32 = 1.0 / TICK_HZ as f32;

/// A body that walks, runs and jumps, as tall and wide as its `Solid`. Its `Steer` says where to, its `Stance` how it is.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(
    Transform,
    // For the model below it.
    Visibility,
    Solid,
    Steer,
    Stance,
    Near,
    RigidBody = RigidBody::Kinematic,
    CustomPositionIntegration,
    // Else the solver, to which it is as heavy as the world, pushes what it is about to touch.
    SpeculativeCcd::ZERO
)]
pub struct Character {
    /// Metres a second, along the ground.
    pub speed: f32,
    pub crouch_speed: f32,
    /// As fast as this it can get by steering in the air. One that is faster stays so.
    pub air_speed: f32,
    /// Metres a second, each second: how soon it is at its speed, and stands again.
    pub acceleration: f32,
    pub air_acceleration: f32,
    /// How high a jump lifts it, in metres.
    pub jump_height: f32,
    /// In degrees. It slides off what is steeper.
    pub steepest_slope: f32,
    /// What it walks up without a jump, in metres.
    pub step_height: f32,
    /// How far the ground may fall away under it, as at a stair or the top of a ramp, before it leaves it. In metres.
    pub ground_hold: f32,
    /// How tall it is when it crouches, in metres.
    pub crouch_height: f32,
    /// The most it pushes a Dynamic body with, in newtons.
    pub push_force: f32,
    /// Degrees a second that it turns to where it goes. With 0 it only turns with what it stands on.
    pub turn_speed: f32,
    /// How long it can still jump after it walked off an edge, in seconds.
    pub coyote_time: f32,
    /// How long before it lands a jump can be asked for, in seconds.
    pub jump_buffer: f32,
}

impl Default for Character {
    fn default() -> Self {
        Self {
            speed: 5.0,
            crouch_speed: 2.0,
            air_speed: 5.0,
            acceleration: 40.0,
            air_acceleration: 15.0,
            jump_height: 1.2,
            steepest_slope: 45.0,
            step_height: 0.35,
            ground_hold: 0.35,
            crouch_height: 1.2,
            push_force: 300.0,
            turn_speed: 720.0,
            coyote_time: 0.1,
            jump_buffer: 0.1,
        }
    }
}

impl Character {
    /// How fast it goes over the ground at most, in metres a second.
    pub fn pace(&self, stance: &Stance) -> f32 {
        match stance.crouching {
            true => self.crouch_speed,
            false => self.speed,
        }
    }
}

/// What a `Character` is to do. It stays until it is changed, but for the jump.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Steer {
    /// How much to go right and forward, as a 2D action gives it. 1 is full speed.
    pub go: Vec2,
    /// Where forward is, in degrees turned left from -Z. With the `yaw` of a camera's `Follow`: away from that camera.
    pub heading: f32,
    /// Jump once. It is false again when it was heard.
    pub jump: bool,
    /// It stands up again when this is false and there is room.
    pub crouch: bool,
    /// On the ground this goes before `go`, for one tick: how the root motion of an animation, or a script, moves it.
    pub drive: Option<Drive>,
}

impl Steer {
    /// Which way it is to go in the world, 1 long at full speed.
    pub fn wish(&self) -> Vec3 {
        Quat::from_rotation_y(self.heading.to_radians())
            * vec3(self.go.x, 0.0, -self.go.y).clamp_length_max(1.0)
    }
}

/// A way that is given, and not one that it gets to by its own speed.
#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Drive {
    /// Metres a second along the axes of the world. Up and down are the ground's.
    pub velocity: Vec3,
    /// Radians a second to the left.
    pub turn: f32,
}

/// How a `Character` is after the last tick: all that the next one goes on from.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Stance {
    /// Metres a second. On the ground it is level and leaves out how the ground itself moves.
    pub velocity: Vec3,
    /// None in the air, and on what is too steep to stand on.
    pub ground: Option<Ground>,
    pub crouching: bool,
    /// Ticks for which it can still jump in the air.
    pub may_jump: u32,
    /// Ticks for which a jump that was asked for still waits for the ground.
    pub wants_jump: u32,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Ground {
    /// The id of what it stands on.
    pub entity: u64,
    pub point: Vec3,
    /// Which way the ground faces.
    pub normal: Vec3,
}

/// The bodies it touches. They are `SKIN` away, so Avian doesn't know.
#[derive(Component, Default)]
pub struct Near(pub Vec<Entity>);

pub fn check_character(character: &mut Character) -> Result<(), String> {
    let Character {
        speed,
        crouch_speed,
        air_speed,
        acceleration,
        air_acceleration,
        jump_height,
        steepest_slope,
        step_height,
        ground_hold,
        crouch_height,
        push_force,
        turn_speed,
        coyote_time,
        jump_buffer,
    } = *character;
    let sizes = [
        speed,
        crouch_speed,
        air_speed,
        acceleration,
        air_acceleration,
        jump_height,
        step_height,
        ground_hold,
        push_force,
        turn_speed,
        coyote_time,
        jump_buffer,
    ];
    if sizes.iter().any(|size| *size < 0.0) || crouch_height <= 0.0 {
        return Err("no number may be below zero, and crouch_height must be above it".into());
    }
    match (0.0..90.0).contains(&steepest_slope) {
        true => Ok(()),
        false => Err("steepest_slope is from 0 up to, not including, 90 degrees".into()),
    }
}

pub fn plugin(app: &mut App) {
    // One that is put in from outside may say that it crouches.
    app.add_observer(|stance: On<Insert<Stance>>, mut commands: Commands| {
        (commands.entity(stance.entity)).queue_silenced(shape::harden);
    })
    .add_systems(
        FixedPostUpdate,
        (crouch, walk).chain().before(PhysicsSystems::First),
    );
}

/// A form made lower from the top, for one that crouches. The feet stay where they are.
pub fn lower(form: &Collider, height: f32) -> Collider {
    let size = |form: &Collider| form.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
    let tall = size(form).size().y;
    if height >= tall {
        return form.clone();
    }
    let low = match form.shape_scaled().as_capsule() {
        // Squashed, its round ends would be round no more.
        Some(capsule) => {
            Collider::capsule(capsule.radius, (height - 2.0 * capsule.radius).max(0.0))
        }
        None => {
            let mut low = form.clone();
            low.set_scale(form.scale() * vec3(1.0, height / tall, 1.0), 16);
            low
        }
    };
    let feet = Vec3::Y * (size(form).min.y - size(&low).min.y);
    Collider::compound(vec![(feet, Quat::IDENTITY, low)])
}

/// All characters that don't lie, lowest id first, so that every run goes through them in the same order.
fn all(world: &mut World) -> Vec<Entity> {
    let mut all = world.query_filtered::<(&SceneId, Entity), (With<Character>, Without<Fallen>)>();
    let mut all: Vec<_> = all.iter(world).map(|(id, entity)| (id.0, entity)).collect();
    all.sort_unstable();
    all.into_iter().map(|(_, entity)| entity).collect()
}

/// The character that an entity is, or is below.
pub fn above(world: &World, entity: Entity) -> Option<Entity> {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let mut line = std::iter::successors(Some(entity), above);
    line.find(|entity| world.get::<Character>(*entity).is_some())
}

/// All but its own parts, which are nothing it could bump into: also those with a body of their own, such as what is solid
/// on the bones of its model.
pub fn others(world: &World, entity: Entity) -> SpatialQueryFilter {
    let mut own = vec![entity];
    let mut next = 0;
    while let Some(part) = own.get(next) {
        next += 1;
        own.extend(world.get::<Children>(*part).into_iter().flatten());
    }
    let limbs = world.get::<Limbs>(entity).into_iter();
    let limbs = limbs.flat_map(|limbs| limbs.0.iter().copied());
    SpatialQueryFilter::from_excluded_entities(own.into_iter().chain(limbs))
}

/// Makes those low that are to crouch, and lets those stand up that have room.
pub fn crouch(world: &mut World, space: &mut SystemState<MoveAndSlide>) {
    for entity in all(world) {
        let (Some(steer), Some(stance)) = (world.get::<Steer>(entity), world.get::<Stance>(entity))
        else {
            continue;
        };
        if steer.crouch == stance.crouching || (stance.crouching && !has_room(world, space, entity))
        {
            continue;
        }
        let crouching = steer.crouch;
        let mut stance = world.get_mut::<Stance>(entity).expect("asked above");
        stance.crouching = crouching;
        shape::harden(world.entity_mut(entity));
    }
}

/// Whether nothing is where it would be if it stood up.
fn has_room(world: &World, space: &mut SystemState<MoveAndSlide>, entity: Entity) -> bool {
    /// It may touch.
    const DEPTH: f32 = 0.001;
    let (Some(form), Ok(space)) = (shape::form(world, entity), space.get(world)) else {
        return true;
    };
    let place = place(world, entity).compute_transform();
    let mut room = true;
    space.intersections(
        &form,
        place.translation,
        place.rotation,
        0.0,
        &others(world, entity),
        |_, contact, _| {
            room = contact.penetration < DEPTH;
            room
        },
    );
    room
}

fn walk(world: &mut World, space: &mut SystemState<MoveAndSlide>) {
    let mut moving = SpatialQueryFilter::default().excluded_entities;
    let mut colliders = world.query::<(Entity, &ColliderOf)>();
    for (entity, of) in colliders.iter(world) {
        if !world
            .get::<RigidBody>(of.body)
            .is_some_and(RigidBody::is_static)
        {
            moving.insert(entity);
        }
    }
    let still = SpatialQueryFilter::from_excluded_entities(moving);
    let all = all(world);
    // Side by side, as if all others stood still. Then in turn those again that come near one before them, so that the
    // result is the same as if all went in turn.
    let alone: Vec<Option<Went>> = {
        let world = &*world;
        let Ok(space) = space.get(world) else { return };
        let went = all.par_splat_map(ComputeTaskPool::get(), None, |_, some| {
            let went = |entity: &Entity| tick(world, &space, &still, *entity);
            some.iter().map(went).collect::<Vec<_>>()
        });
        went.into_iter().flatten().collect()
    };
    let mut before: Vec<(Vec2, f32)> = Vec::new();
    let mut pushed: Vec<Entity> = Vec::new();
    for (entity, went) in all.into_iter().zip(alone) {
        let Some(mut went) = went else { continue };
        let (at, reach) = (went.place.translation.xz(), went.reach);
        let is_near =
            |(other, far): &(Vec2, f32)| at.distance_squared(*other) < (far + reach).powi(2);
        if before.iter().any(is_near) || went.leans.iter().any(|body| pushed.contains(body)) {
            let Ok(space) = space.get(world) else { return };
            let Some(again) = tick(world, &space, &still, entity) else {
                continue;
            };
            went = again;
        }
        before.push((went.place.translation.xz(), went.reach));
        pushed.extend(went.pushes.iter().map(|(body, ..)| *body));
        put(world, entity, went.place);
        let mut entity = world.entity_mut(entity);
        if let Some(mut steer) = entity.get_mut::<Steer>() {
            steer.jump = false;
            steer.drive = None;
        }
        if let Some(mut stance) = entity.get_mut::<Stance>() {
            *stance = went.stance;
        }
        entity.insert((
            Near(went.near),
            LinearVelocity(went.velocity),
            // Avian takes the Transform over only when it is some way off, and what it had before would live on in it.
            Position(went.place.translation),
            Rotation(went.place.rotation),
        ));
        for (body, impulse, point) in went.pushes {
            let mut bodies = world.query::<Forces>();
            if let Ok(mut body) = bodies.get_mut(world, body) {
                body.apply_linear_impulse_at_point(impulse, point);
            }
        }
    }
}

/// Where a character goes in this tick.
fn tick(
    world: &World,
    space: &MoveAndSlide,
    still: &SpatialQueryFilter,
    entity: Entity,
) -> Option<Went> {
    let form = world.get::<Collider>(entity)?;
    let settings = world.get::<Character>(entity)?;
    let walker = Walker {
        world,
        space,
        form,
        settings,
        flat: settings.steepest_slope.to_radians().cos(),
        feet: -form.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0).min.y,
        others: others(world, entity),
        still,
    };
    walker.tick(entity)
}

/// What a tick makes of a character.
struct Went {
    place: Transform,
    stance: Stance,
    near: Vec<Entity>,
    /// As it was seen to move.
    velocity: Vec3,
    /// Body, impulse and where it is pushed.
    pushes: Vec<(Entity, Vec3, Vec3)>,
    /// No farther from its place is all that decided this, but for the bodies that it leans on.
    reach: f32,
    leans: Vec<Entity>,
}

/// One character in one tick, and what it moves through. Bodies are where the last tick left them.
struct Walker<'a, 'w, 's> {
    world: &'a World,
    space: &'a MoveAndSlide<'w, 's>,
    form: &'a Collider,
    settings: &'a Character,
    /// The normal of the steepest ground it can stand on is this far up.
    flat: f32,
    /// How far its feet are below its place.
    feet: f32,
    others: SpatialQueryFilter,
    /// Lets it feel only what never moves.
    still: &'a SpatialQueryFilter,
}

/// The ground under a character.
struct Footing {
    /// Where it stands on it.
    at: Vec3,
    body: Entity,
    point: Vec3,
    normal: Vec3,
}

/// A body that it is next to.
struct Contact {
    body: Entity,
    point: Vec3,
    /// Out of the body.
    normal: Vec3,
}

impl Walker<'_, '_, '_> {
    fn tick(&self, entity: Entity) -> Option<Went> {
        let Character {
            air_speed,
            acceleration,
            air_acceleration,
            jump_height,
            ground_hold,
            turn_speed,
            coyote_time,
            jump_buffer,
            ..
        } = *self.settings;
        let ticks = |seconds: f32| (seconds / TICK).round() as u32;
        let steer = self.world.get::<Steer>(entity)?;
        let mut stance = self.world.get::<Stance>(entity)?.clone();
        let gravity = -self.world.resource::<Gravity>().0.y;
        let mut place = place(self.world, entity).compute_transform();
        let start = place.translation;
        let wish = steer.wish();

        let mut at = self.out_of_others(start);
        let ground = stance.ground.take();
        let stood = ground.is_some();
        if stood {
            stance.may_jump = ticks(coyote_time);
        }
        if steer.jump {
            stance.wants_jump = ticks(jump_buffer) + 1;
        }
        // One that leaves the ground takes the ground's motion along.
        let stood_on = ground.as_ref().and_then(|ground| {
            let ids = self.world.resource::<Ids>();
            ids.whole(locus_protocol::Id(ground.entity))
        });
        let along = stood_on.map_or(Vec3::ZERO, |body| self.ride(body, self.under(at)).0 / TICK);
        let drive = steer.drive.as_ref().filter(|_| stood);
        let jumps = stance.wants_jump > 0 && (stood || stance.may_jump > 0);
        let mut velocity = stance.velocity;
        // What it wants, whatever is in the way.
        let pushing;
        let footing = match ground {
            Some(ground) if !jumps => {
                let speed = self.settings.pace(&stance);
                velocity = match drive {
                    Some(drive) => drive.velocity.with_y(0.0),
                    None => (velocity.with_y(0.0)).move_towards(wish * speed, acceleration * TICK),
                };
                pushing = velocity;
                let went = self.go(at, velocity, ground.normal);
                at = went.0;
                velocity = went.1;
                let footing = self.footing(at, ground_hold.max(NEAR), velocity);
                if footing.is_none() {
                    velocity += along;
                }
                footing
            }
            ground => {
                if jumps {
                    velocity += ground.map_or(Vec3::ZERO, |_| along.with_y(0.0));
                    velocity.y = (2.0 * gravity.max(0.0) * jump_height).sqrt() + along.y.max(0.0);
                    stance.may_jump = 0;
                    stance.wants_jump = 0;
                }
                if let Some(ahead) = wish.try_normalize() {
                    let level = velocity.with_y(0.0);
                    let speed = level.length().max(air_speed * wish.length());
                    velocity = level
                        .move_towards(ahead * speed, air_acceleration * TICK)
                        .with_y(velocity.y);
                }
                // Half before and half after, so that a jump is as high as it should be at any tick rate.
                velocity.y -= gravity * TICK / 2.0;
                pushing = velocity;
                let falls = velocity.y;
                let from = at;
                (at, velocity) = self.slide(at, velocity, &[], &self.others);
                velocity.y -= gravity * TICK / 2.0;
                self.land(from, at, falls, &mut velocity)
            }
        };
        if !stood {
            stance.may_jump = stance.may_jump.saturating_sub(1);
        }
        stance.wants_jump = stance.wants_jump.saturating_sub(1);
        at = footing.as_ref().map_or(at, |footing| footing.at);
        // What never moves has the last word: nothing pushes it through a wall.
        at += self.depenetrate(at, self.still);

        let near = self.near(at);
        let pushes = self.pushes(&near, pushing);
        let mut yaw = place.rotation.to_euler(EulerRot::YXZ).0;
        if let Some(drive) = drive {
            yaw += drive.turn * TICK;
        } else if wish != Vec3::ZERO {
            let left = angle(f32::atan2(-wish.x, -wish.z) - yaw);
            let most = turn_speed.to_radians() * TICK;
            yaw += left.clamp(-most, most);
        }
        if let Some(Footing {
            body,
            point,
            normal,
            ..
        }) = footing
        {
            let (goes, turns) = self.ride(body, self.under(at));
            if goes != Vec3::ZERO {
                let mut all_else = self.others.clone();
                let own = self.world.get::<RigidBodyColliders>(body).into_iter();
                (all_else.excluded_entities).extend(own.flatten().chain([body]));
                at = self.slide(at, goes / TICK, &[], &all_else).0;
            }
            yaw += turns;
            stance.ground = Some(Ground {
                entity: owner(self.world, body).map_or(0, |id| id.0),
                point,
                normal,
            });
        }
        stance.velocity = velocity;
        place.translation = at;
        place.rotation = Quat::from_rotation_y(yaw);
        let mut near: Vec<Entity> = near.into_iter().map(|contact| contact.body).collect();
        near.sort_unstable();
        near.dedup();
        let size = self.form.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0).size().xz();
        let fastest = (at - start).length().max(pushing.length() * TICK);
        let leans = near.iter().copied().chain(stood_on).collect();
        Some(Went {
            place,
            stance,
            near,
            velocity: (at - start) / TICK,
            pushes,
            // Its whole width instead of half: some more than any of its looks go.
            reach: size.max_element() + 2.0 * fastest + SKIN * 4.0,
            leans,
        })
    }

    /// Its feet at a place.
    fn under(&self, at: Vec3) -> Vec3 {
        at - Vec3::Y * self.feet
    }

    fn body(&self, collider: Entity) -> Entity {
        (self.world.get::<ColliderOf>(collider)).map_or(collider, |of| of.body)
    }

    fn sweep(&self, from: Vec3, by: Vec3, filter: &SpatialQueryFilter) -> Option<MoveHitData> {
        (self.space).cast_move(self.form, from, Quat::IDENTITY, by, SKIN, filter)
    }

    fn depenetrate(&self, at: Vec3, filter: &SpatialQueryFilter) -> Vec3 {
        let config = DepenetrationConfig {
            skin_width: SKIN,
            ..default()
        };
        (self.space).depenetrate(self.form, at, Quat::IDENTITY, &config, filter)
    }

    /// Where it is when nothing is in it any more that has moved into it. What never moves stops it on the way there.
    fn out_of_others(&self, at: Vec3) -> Vec3 {
        let by = self.depenetrate(at, &self.others);
        match self.sweep(at, by, self.still) {
            Some(hit) => at + by.normalize_or_zero() * hit.distance.min(by.length()),
            None => at + by,
        }
    }

    /// Moves for a tick and slides along what is in the way.
    fn slide(
        &self,
        from: Vec3,
        velocity: Vec3,
        planes: &[Dir3],
        filter: &SpatialQueryFilter,
    ) -> (Vec3, Vec3) {
        let config = MoveAndSlideConfig {
            skin_width: SKIN,
            planes: planes.to_vec(),
            ..default()
        };
        let went = self.space.move_and_slide(
            self.form,
            from,
            Quat::IDENTITY,
            velocity,
            std::time::Duration::from_secs_f32(TICK),
            &config,
            filter,
            |hit| {
                // What is too steep to walk on is a wall for one who walks into it, and does not lift it.
                if hit.normal.y > 0.0 && hit.normal.y < self.flat {
                    let wall = hit.normal.with_y(0.0).normalize();
                    *hit.velocity -= hit.velocity.dot(wall).min(0.0) * wall;
                }
                MoveAndSlideHitResponse::Accept
            },
        );
        (went.position, went.projected_velocity)
    }

    /// Walks for a tick over ground that faces `normal`, up a step if one is in the way. Gives the place and what is left
    /// of the velocity.
    fn go(&self, from: Vec3, velocity: Vec3, normal: Vec3) -> (Vec3, Vec3) {
        /// Less than this of the way is as good as nothing.
        const LITTLE: f32 = 1e-4;
        let speed = velocity.length();
        if speed < LITTLE {
            return (from, Vec3::ZERO);
        }
        let far = |to: Vec3| (to - from).with_y(0.0).dot(velocity / speed);
        let slope = velocity.reject_from_normalized(normal).normalize_or_zero() * speed;
        let planes = Dir3::new(normal)
            .map(|normal| vec![normal])
            .unwrap_or_default();
        let (direct, _) = self.slide(from, slope, &planes, &self.others);
        if far(direct) > far(from + slope * TICK) - LITTLE {
            return (direct, velocity);
        }
        if let Some(up) = self.step(from, velocity)
            && far(up) > far(direct) + LITTLE
        {
            return (up, velocity);
        }
        // Bodies that it can push do not slow it: how fast they go decides how fast it follows.
        let walls: Vec<Dir3> = (self.near(direct).iter())
            .filter(|contact| contact.normal.y.abs() < self.flat && !self.is_dynamic(contact.body))
            .filter_map(|contact| Dir3::new(contact.normal.with_y(0.0)).ok())
            .collect();
        (direct, MoveAndSlide::project_velocity(velocity, &walls))
    }

    /// Up, on, and down again, if that leads onto something to stand on.
    fn step(&self, from: Vec3, velocity: Vec3) -> Option<Vec3> {
        let height = self.settings.step_height;
        let hit = self.sweep(from, Vec3::Y * height, &self.others);
        let rise = hit.map_or(height, |hit| hit.distance.min(height));
        let (over, _) = self.slide(from + Vec3::Y * rise, velocity, &[], &self.others);
        let Some(hit) = self.sweep(over, Vec3::NEG_Y * rise, &self.others) else {
            // So little of a way that it is not over the step yet. It has to be gone, or a slow one never gets there.
            return Some(over - Vec3::Y * rise);
        };
        // Its round end could roll over an edge that is higher still.
        let fits = hit.point1.y - self.under(from).y <= height + SKIN;
        let is_flat = hit.normal1.y >= self.flat || self.edge(&hit).is_some();
        (fits && is_flat).then(|| over - Vec3::Y * hit.distance)
    }

    /// Its round end meets the edge of a step at any angle. What counts then is the top behind it: which way that faces, if
    /// it can stand there.
    fn edge(&self, hit: &MoveHitData) -> Option<Vec3> {
        /// How far behind the edge, and from how far above.
        const BEHIND: f32 = 0.02;
        let behind = hit.point1 - hit.normal1.with_y(0.0).normalize_or_zero() * BEHIND;
        let top = self.floor(behind + Vec3::Y * BEHIND, BEHIND * 2.0)?;
        (top.normal.y >= self.flat).then_some(top.normal)
    }

    /// What is straight below a point.
    fn floor(&self, from: Vec3, reach: f32) -> Option<RayHitData> {
        self.space.spatial_query.cast_ray_predicate(
            from,
            Dir3::NEG_Y,
            reach,
            true,
            &self.others,
            &|entity| self.space.colliders.contains(entity),
        )
    }

    /// The ground no more than `reach` below, if one that goes this way can stand on it.
    fn footing(&self, from: Vec3, reach: f32, velocity: Vec3) -> Option<Footing> {
        /// A floor that faces up as much as this is level.
        const LEVEL: f32 = 0.9999;
        let hit = self.sweep(from, Vec3::NEG_Y * reach, &self.others);
        // Against a form kilometres wide the sweep is off by centimetres and degrees, or misses it (parry); a ray is
        // not. A level floor below the middle is met by the lowest point, so where the sweep met nothing higher, the ray
        // has the say.
        let under = self.floor(from, self.feet + reach).filter(|floor| {
            let top = from.y - floor.distance;
            floor.normal.y >= LEVEL
                && hit.is_none_or(|hit| hit.entity == floor.entity && hit.point1.y <= top + SKIN)
        });
        if let Some(floor) = under {
            let drop = (floor.distance - self.feet - SKIN).clamp(0.0, reach);
            return Some(Footing {
                at: from - Vec3::Y * drop,
                body: self.body(floor.entity),
                point: from - Vec3::Y * floor.distance,
                normal: floor.normal,
            });
        }
        let hit = hit?;
        let normal = if hit.normal1.y >= self.flat {
            hit.normal1
        } else {
            // On the edge of a step it stands if it climbs it, or if the next one is near below: else it hangs on a cliff.
            // Beside a steep slope it stands on the floor there.
            let edge = self.edge(&hit);
            if edge.is_some() && velocity.dot(hit.normal1.with_y(0.0)) < 0.0 {
                edge?
            } else {
                let below = edge.map_or(NEAR, |_| self.settings.step_height);
                let floor = self.floor(from, self.feet + below)?;
                (floor.normal.y >= self.flat).then_some(floor.normal)?
            }
        };
        Some(Footing {
            at: from - Vec3::Y * hit.distance.min(reach),
            body: self.body(hit.entity),
            point: hit.point1,
            normal,
        })
    }

    /// Whether a way through the air ends on the ground. Then the velocity is the one over the ground.
    fn land(&self, from: Vec3, at: Vec3, falls: f32, velocity: &mut Vec3) -> Option<Footing> {
        let footing = self.footing(at, NEAR, *velocity).or_else(|| {
            // Held between slopes, none of which it could stand on: it would hang there for ever.
            let wedged = falls < 0.0 && at.y - from.y > falls * TICK / 10.0;
            let hit = wedged.then(|| self.sweep(at, Vec3::NEG_Y * NEAR, &self.others))??;
            Some(Footing {
                at,
                body: self.body(hit.entity),
                point: hit.point1,
                normal: Vec3::Y,
            })
        })?;
        let along = self.ride(footing.body, self.under(footing.at)).0 / TICK;
        if velocity.y > along.y {
            return None;
        }
        *velocity = (*velocity - along).with_y(0.0);
        Some(footing)
    }

    /// How far a point on a body goes with it in this tick, and how far it turns about the vertical, in radians.
    fn ride(&self, body: Entity, point: Vec3) -> (Vec3, f32) {
        let world = self.world;
        // Two characters are no platforms for each other.
        let (None, Some(was), Some(turned)) = (
            world.get::<Character>(body),
            world.get::<Position>(body),
            world.get::<Rotation>(body),
        ) else {
            return (Vec3::ZERO, 0.0);
        };
        // A script may have put it elsewhere in this tick, and the physics will move it on by its velocity.
        let now = place(world, body).compute_transform();
        let linear = world
            .get::<LinearVelocity>(body)
            .map_or(Vec3::ZERO, |by| by.0);
        let angular = world
            .get::<AngularVelocity>(body)
            .map_or(Vec3::ZERO, |by| by.0);
        let middle = world
            .get::<ComputedCenterOfMass>(body)
            .map_or(Vec3::ZERO, |of| of.0);
        let next = Quat::from_scaled_axis(angular * TICK) * now.rotation;
        let on_it = turned.0.inverse() * (point - was.0);
        let to = now.translation + now.rotation * middle + linear * TICK + next * (on_it - middle);
        let turns = (next * turned.0.inverse()).to_euler(EulerRot::YXZ).0;
        // Less is only the rounding of numbers.
        match to.distance(point) < 1e-5 && turns.abs() < 1e-5 {
            true => (Vec3::ZERO, 0.0),
            false => (to - point, turns),
        }
    }

    fn near(&self, at: Vec3) -> Vec<Contact> {
        let mut near = Vec::new();
        self.space.intersections(
            self.form,
            at,
            Quat::IDENTITY,
            SKIN * 2.0,
            &self.others,
            |collider, contact, normal| {
                near.push(Contact {
                    body: self.body(collider),
                    point: contact.point,
                    normal: *normal,
                });
                true
            },
        );
        near
    }

    fn is_dynamic(&self, body: Entity) -> bool {
        self.world
            .get::<RigidBody>(body)
            .is_some_and(RigidBody::is_dynamic)
    }

    /// Pushes what is in the way until it goes as fast as the character wants to, with no more than its force.
    fn pushes(&self, near: &[Contact], velocity: Vec3) -> Vec<(Entity, Vec3, Vec3)> {
        let mut left = self.settings.push_force * TICK;
        let mut pushes: Vec<(Entity, Vec3, Vec3)> = Vec::new();
        for contact in near {
            let Some(ahead) = (-contact.normal).with_y(0.0).try_normalize() else {
                continue;
            };
            if contact.normal.y.abs() >= self.flat
                || !self.is_dynamic(contact.body)
                || pushes.iter().any(|(body, ..)| *body == contact.body)
            {
                continue;
            }
            let world = self.world;
            let goes = world
                .get::<LinearVelocity>(contact.body)
                .map_or(Vec3::ZERO, |by| by.0);
            let mass = world
                .get::<ComputedMass>(contact.body)
                .map_or(0.0, |mass| mass.value());
            let impulse = ((velocity - goes).dot(ahead) * mass).clamp(0.0, left);
            if impulse > 0.0 {
                left -= impulse;
                pushes.push((contact.body, ahead * impulse, contact.point));
            }
        }
        pushes
    }
}

/// The same angle, between half a turn left and half a turn right.
pub fn angle(radians: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (radians + PI).rem_euclid(TAU) - PI
}
