//! Active ragdoll spike: a capsule humanoid on Avian joints, driven toward a target pose.
//! Hinges use Avian's built-in motor; ball joints have none, so they get implicit PD torques.
//! The shortest-arc quaternion error follows bevy_animation_graph's ragdoll pose following
//! (ragdoll/relative_kinematic_body.rs, MIT OR Apache-2.0, mbrea-c and contributors).

use std::f32::consts::{PI, TAU};

use avian3d::{
    dynamics::{
        integrator::IntegrationSystems,
        solver::{
            schedule::{SubstepSchedule, SubstepSolverSystems},
            solver_body::{SolverBodies, SolverBodyIndex},
        },
    },
    prelude::*,
};
use bevy::{prelude::*, time::TimeUpdateStrategy};

#[derive(Clone, Copy, Debug)]
pub enum Joint {
    /// Spherical joint: swing cone half-angle and symmetric twist, radians.
    Ball { swing: f32, twist: f32 },
    /// Revolute joint about +X: allowed angle range, radians.
    Hinge { min: f32, max: f32 },
}

#[derive(Clone, Copy)]
pub struct Gains {
    pub hz: f32,
    pub zeta: f32,
    pub max_torque: f32,
}

/// Target rotation relative to the parent: a scaled axis `bias + amp * sin(2 pi f t + phase)`.
/// Hinges read only the X component.
#[derive(Clone, Copy, Default)]
pub struct Motion {
    pub bias: Vec3,
    pub amp: Vec3,
    pub phase: f32,
}

impl Motion {
    pub fn at(&self, t: f32) -> Vec3 {
        self.bias + self.amp * (TAU * POSE_HZ * t + self.phase).sin()
    }
}

pub struct Link {
    pub parent: usize,
    /// World position of the joint in the rest pose (every bone upright, identity rotation).
    pub anchor: Vec3,
    pub joint: Joint,
    pub gains: Gains,
    pub motion: Motion,
}

pub struct Bone {
    pub name: &'static str,
    pub center: Vec3,
    pub radius: f32,
    pub length: f32,
    pub mass: f32,
    /// `None` for the root.
    pub link: Option<Link>,
}

pub const POSE_HZ: f32 = 0.5;
/// Physics substeps per tick. Avian's default of 6 leaves a ragdoll lying on the floor jittering at 60 Hz.
pub const SUBSTEPS: u32 = 12;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
const fn gains(max_torque: f32) -> Gains {
    Gains {
        hz: 4.0,
        zeta: 1.0,
        max_torque,
    }
}
/// Avian's motor scales its spring by the bodies' inertia about their own centres, not about the
/// joint, so it is several times softer than asked. Hinge rows ask for more to make up for it.
const fn hinge_gains(max_torque: f32) -> Gains {
    Gains {
        hz: 10.0,
        zeta: 1.0,
        max_torque,
    }
}
const fn ball(swing: f32, twist: f32) -> Joint {
    Joint::Ball { swing, twist }
}
const fn hinge(min: f32, max: f32) -> Joint {
    Joint::Hinge { min, max }
}
const fn motion(bias: Vec3, amp: Vec3, phase: f32) -> Motion {
    Motion { bias, amp, phase }
}
const fn bone(
    name: &'static str,
    center: Vec3,
    radius: f32,
    length: f32,
    mass: f32,
    link: Option<Link>,
) -> Bone {
    Bone {
        name,
        center,
        radius,
        length,
        mass,
        link,
    }
}
const fn link(
    parent: usize,
    anchor: Vec3,
    joint: Joint,
    gains: Gains,
    motion: Motion,
) -> Option<Link> {
    Some(Link {
        parent,
        anchor,
        joint,
        gains,
        motion,
    })
}

pub const PELVIS: usize = 0;
pub const TORSO: usize = 1;

/// The skeleton. Parents come before children. +X is the character's left, +Z its front.
pub const SKELETON: [Bone; 11] = [
    bone("pelvis", v(0.0, 1.00, 0.0), 0.12, 0.08, 11.0, None),
    bone(
        "torso",
        v(0.0, 1.36, 0.0),
        0.14,
        0.22,
        27.0,
        link(
            0,
            v(0.0, 1.14, 0.0),
            ball(0.6, 0.5),
            gains(600.0),
            motion(Vec3::ZERO, v(0.0, 0.15, 0.0), 0.0),
        ),
    ),
    bone(
        "head",
        v(0.0, 1.75, 0.0),
        0.11,
        0.06,
        5.0,
        link(
            1,
            v(0.0, 1.62, 0.0),
            ball(0.7, 0.8),
            gains(60.0),
            motion(Vec3::ZERO, v(0.15, 0.0, 0.0), 0.0),
        ),
    ),
    bone(
        "upper_arm_l",
        v(0.25, 1.35, 0.0),
        0.05,
        0.22,
        2.2,
        link(
            1,
            v(0.25, 1.48, 0.0),
            ball(1.8, 1.0),
            gains(120.0),
            motion(v(0.0, 0.0, 0.25), v(0.7, 0.0, 0.0), 0.0),
        ),
    ),
    bone(
        "lower_arm_l",
        v(0.25, 1.04, 0.0),
        0.045,
        0.22,
        1.6,
        link(
            3,
            v(0.25, 1.195, 0.0),
            hinge(-2.4, 0.0),
            hinge_gains(80.0),
            motion(v(-0.9, 0.0, 0.0), v(0.4, 0.0, 0.0), 0.0),
        ),
    ),
    bone(
        "upper_arm_r",
        v(-0.25, 1.35, 0.0),
        0.05,
        0.22,
        2.2,
        link(
            1,
            v(-0.25, 1.48, 0.0),
            ball(1.8, 1.0),
            gains(120.0),
            motion(v(0.0, 0.0, -0.25), v(0.7, 0.0, 0.0), PI),
        ),
    ),
    bone(
        "lower_arm_r",
        v(-0.25, 1.04, 0.0),
        0.045,
        0.22,
        1.6,
        link(
            5,
            v(-0.25, 1.195, 0.0),
            hinge(-2.4, 0.0),
            hinge_gains(80.0),
            motion(v(-0.9, 0.0, 0.0), v(0.4, 0.0, 0.0), PI),
        ),
    ),
    bone(
        "thigh_l",
        v(0.10, 0.69, 0.0),
        0.07,
        0.30,
        8.0,
        link(
            0,
            v(0.10, 0.91, 0.0),
            ball(1.2, 0.4),
            gains(400.0),
            motion(v(0.0, 0.0, 0.08), v(0.35, 0.0, 0.0), PI),
        ),
    ),
    bone(
        "shin_l",
        v(0.10, 0.245, 0.0),
        0.055,
        0.34,
        4.5,
        link(
            7,
            v(0.10, 0.47, 0.0),
            hinge(0.0, 2.4),
            hinge_gains(250.0),
            motion(v(0.7, 0.0, 0.0), v(0.5, 0.0, 0.0), 0.0),
        ),
    ),
    bone(
        "thigh_r",
        v(-0.10, 0.69, 0.0),
        0.07,
        0.30,
        8.0,
        link(
            0,
            v(-0.10, 0.91, 0.0),
            ball(1.2, 0.4),
            gains(400.0),
            motion(v(0.0, 0.0, -0.08), v(0.35, 0.0, 0.0), 0.0),
        ),
    ),
    bone(
        "shin_r",
        v(-0.10, 0.245, 0.0),
        0.055,
        0.34,
        4.5,
        link(
            9,
            v(-0.10, 0.47, 0.0),
            hinge(0.0, 2.4),
            hinge_gains(250.0),
            motion(v(0.7, 0.0, 0.0), v(0.5, 0.0, 0.0), PI),
        ),
    ),
];

/// Where the root is and whether the world has a floor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pelvis {
    /// Static pelvis, no floor.
    Pinned,
    /// Dynamic pelvis, starting tipped backwards above a floor.
    Free,
}

#[derive(Resource, Clone)]
pub struct Rig {
    pub pelvis: Pelvis,
    /// Per bone target; the root's entry is unused. Starts as the table's.
    pub targets: [Motion; SKELETON.len()],
    /// Multiplier on every target's amplitude: 0 holds the bias pose, 1 loops.
    pub swing: f32,
}

impl Rig {
    pub fn new(pelvis: Pelvis, swing: f32) -> Self {
        let targets = std::array::from_fn(|i| {
            SKELETON[i]
                .link
                .as_ref()
                .map_or_else(Motion::default, |l| l.motion)
        });
        Self {
            pelvis,
            targets,
            swing,
        }
    }

    fn target(&self, i: usize, t: f32) -> Vec3 {
        let m = self.targets[i];
        Motion {
            amp: m.amp * self.swing,
            ..m
        }
        .at(t)
    }
}

/// Bone entities by table index, and joint entities by child bone index.
#[derive(Resource)]
pub struct Spawned {
    pub bones: [Entity; SKELETON.len()],
    pub joints: [Option<Entity>; SKELETON.len()],
}

/// Fixed ticks simulated so far.
#[derive(Resource, Default)]
pub struct Ticks(pub u32);

pub struct RagdollPlugin;

impl Plugin for RagdollPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ticks>()
            .init_resource::<BallTargets>()
            .add_systems(Startup, spawn)
            .add_systems(FixedUpdate, drive)
            .add_systems(
                SubstepSchedule,
                muscles
                    .after(IntegrationSystems::Velocity)
                    .before(SubstepSolverSystems::WarmStart),
            );
    }
}

fn spawn(mut commands: Commands, rig: Res<Rig>) {
    let (tip, lift) = match rig.pelvis {
        Pelvis::Pinned => (Quat::IDENTITY, Vec3::ZERO),
        Pelvis::Free => (Quat::from_rotation_x(-0.15), v(0.0, 0.05, 0.0)),
    };
    let place = |p: Vec3| tip * p + lift;
    let bones = std::array::from_fn(|i| {
        let b = &SKELETON[i];
        let volume = PI * b.radius * b.radius * (b.length + 4.0 / 3.0 * b.radius);
        let body = match (rig.pelvis, i) {
            (Pelvis::Pinned, PELVIS) => RigidBody::Static,
            _ => RigidBody::Dynamic,
        };
        commands
            .spawn((
                Name::new(b.name),
                body,
                Collider::capsule(b.radius, b.length),
                ColliderDensity(b.mass / volume),
                Position(place(b.center)),
                Rotation(tip),
                Transform::from_translation(place(b.center)).with_rotation(tip),
                SleepingDisabled,
            ))
            .id()
    });
    let joints = std::array::from_fn(|i| {
        let l = SKELETON[i].link.as_ref()?;
        let (parent, child) = (bones[l.parent], bones[i]);
        let at1 = l.anchor - SKELETON[l.parent].center;
        let at2 = l.anchor - SKELETON[i].center;
        let joint = match l.joint {
            Joint::Ball { swing, twist } => {
                let mut j = SphericalJoint::new(parent, child)
                    .with_local_anchor1(at1)
                    .with_local_anchor2(at2);
                // Avian 0.8 measures "swing" between `twist_axis.any_orthonormal_vector()`, not the twist
                // axis. Z makes that vector the bone axis (Y), giving a real cone and twist. See README.
                j.twist_axis = Vec3::Z;
                j.swing_limit = Some(AngleLimit {
                    min: -swing,
                    max: swing,
                });
                j.twist_limit = Some(AngleLimit {
                    min: -twist,
                    max: twist,
                });
                commands.spawn(j).id()
            }
            Joint::Hinge { min, max } => {
                let mut j = RevoluteJoint::new(parent, child)
                    .with_hinge_axis(Vec3::X)
                    .with_local_anchor1(at1)
                    .with_local_anchor2(at2)
                    .with_angle_limits(min, max);
                j.motor = AngularMotor::new(MotorModel::SpringDamper {
                    frequency: l.gains.hz,
                    damping_ratio: l.gains.zeta,
                })
                .with_max_torque(l.gains.max_torque);
                commands.spawn(j).id()
            }
        };
        commands.entity(joint).insert(JointCollisionDisabled);
        Some(joint)
    });
    commands.insert_resource(Spawned { bones, joints });
    if rig.pelvis == Pelvis::Free {
        commands.spawn((
            RigidBody::Static,
            Collider::cuboid(20.0, 1.0, 20.0),
            Transform::from_xyz(0.0, -0.5, 0.0),
        ));
    }
}

/// World-space state of one bone during a substep.
#[derive(Clone, Copy)]
struct Mass3 {
    at: Vec3,
    rot: Quat,
    spin: Vec3,
    mass: f32,
    inertia: Mat3,
    pinned: bool,
}

/// Inverse inertia about `pivot` of the bones picked by `side`; zero if one of them is pinned.
fn inverse_inertia(bodies: &[Mass3], side: impl Fn(usize) -> bool, pivot: Vec3) -> Mat3 {
    let mut total = Mat3::ZERO;
    for (i, b) in bodies.iter().enumerate().filter(|(i, _)| side(*i)) {
        if bodies[i].pinned {
            return Mat3::ZERO;
        }
        let r = b.at - pivot;
        let outer = Mat3::from_cols(r * r.x, r * r.y, r * r.z);
        total +=
            b.inertia + (Mat3::from_diagonal(Vec3::splat(r.length_squared())) - outer) * b.mass;
    }
    total.inverse()
}

fn in_subtree(mut bone: usize, root: usize) -> bool {
    while bone != root {
        match &SKELETON[bone].link {
            Some(l) => bone = l.parent,
            None => return false,
        }
    }
    true
}

/// This tick's ball joint targets by child bone: rotation relative to the parent, and its rate.
#[derive(Resource, Default)]
struct BallTargets([Option<(Quat, Vec3)>; SKELETON.len()]);

/// Evaluates the pose once per tick: feeds the hinge motors and the ball joint targets.
fn drive(
    rig: Res<Rig>,
    spawned: Res<Spawned>,
    time: Res<Time>,
    mut ticks: ResMut<Ticks>,
    mut balls: ResMut<BallTargets>,
    mut hinges: Query<&mut RevoluteJoint>,
) {
    let dt = time.delta_secs();
    let now = ticks.0 as f32 * dt;
    ticks.0 += 1;
    for (i, bone) in SKELETON.iter().enumerate() {
        let Some(l) = &bone.link else { continue };
        let target = rig.target(i, now + dt);
        let rate = (target - rig.target(i, now)) / dt;
        match l.joint {
            Joint::Hinge { .. } => {
                let mut j = hinges
                    .get_mut(spawned.joints[i].expect("joint"))
                    .expect("hinge");
                j.motor.target_position = target.x;
                j.motor.target_velocity = rate.x;
            }
            Joint::Ball { .. } => balls.0[i] = Some((Quat::from_scaled_axis(target), rate)),
        }
    }
}

/// Applies the ball joints' PD impulses each substep, so damping stays stable for light bones
/// whose own inertia is far below that of the limb they carry.
fn muscles(
    spawned: Res<Spawned>,
    balls: Res<BallTargets>,
    time: Res<Time>,
    bones: Query<(&Position, &Rotation, &ComputedMass, &ComputedAngularInertia)>,
    indices: Query<&SolverBodyIndex>,
    mut solver: ResMut<SolverBodies>,
) {
    let h = time.delta_secs();
    // Static bodies have no solver body: their index stays invalid and every lookup misses.
    let index = spawned
        .bones
        .map(|e| indices.get(e).copied().unwrap_or_default());
    let mut bodies: [Mass3; SKELETON.len()] = std::array::from_fn(|i| {
        let (p, r, m, inertia) = bones.get(spawned.bones[i]).expect("bone");
        let state = solver.get(index[i]);
        let rot = state.map_or(r.0, |s| s.delta_rotation * r.0);
        Mass3 {
            at: p.0 + state.map_or(Vec3::ZERO, |s| s.delta_position),
            rot,
            spin: state.map_or(Vec3::ZERO, |s| s.angular_velocity),
            mass: m.value(),
            inertia: inertia.rotated(rot).value().to_mat3(),
            pinned: state.is_none(),
        }
    });
    for (i, bone) in SKELETON.iter().enumerate() {
        let (Some(l), Some((target, rate))) = (&bone.link, balls.0[i]) else {
            continue;
        };
        let (parent, child) = (bodies[l.parent], bodies[i]);
        let mut error = parent.rot * target * child.rot.inverse();
        if error.w < 0.0 {
            error = -error;
        }
        let spin_error = parent.rot * rate - (child.spin - parent.spin);
        let w = TAU * l.gains.hz;
        let damping = 2.0 * l.gains.zeta * w;
        // Implicit Euler spring-damper, as in Avian's own motor.
        let delta_spin = (error.to_scaled_axis() * w * w + spin_error * damping) * h
            / (1.0 + damping * h + w * w * h * h);
        let pivot = child.at + child.rot * (l.anchor - bone.center);
        let inverse = inverse_inertia(&bodies, |b| in_subtree(b, i), pivot)
            + inverse_inertia(&bodies, |b| !in_subtree(b, i), pivot);
        let impulse = (inverse.inverse() * delta_spin).clamp_length_max(l.gains.max_torque * h);
        for (b, sign) in [(i, 1.0), (l.parent, -1.0)] {
            let Some(inertia) = solver.get_inertia(index[b]) else {
                continue;
            };
            let change = inertia.effective_inv_angular_inertia() * (impulse * sign);
            solver
                .get_mut(index[b])
                .expect("paired with its inertia")
                .angular_velocity += change;
            bodies[b].spin += change;
        }
    }
}

/// A headless app stepped one fixed tick at a time, for tests and reports.
pub struct Sim {
    pub app: App,
    pub hz: u32,
}

impl Sim {
    pub fn new(rig: Rig, hz: u32, substeps: u32) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()))
            .insert_resource(Time::<Fixed>::from_hz(f64::from(hz)))
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
            .insert_resource(SubstepCount(substeps))
            .insert_resource(rig)
            .add_plugins(RagdollPlugin);
        app.finish();
        app.cleanup();
        Self { app, hz }
    }

    pub fn run(&mut self, ticks: u32) {
        let end = self.ticks() + ticks;
        while self.ticks() < end {
            self.app.update();
        }
    }

    pub fn ticks(&self) -> u32 {
        self.app.world().resource::<Ticks>().0
    }

    fn get<C: Component + Copy>(&self, bone: usize) -> C {
        let world = self.app.world();
        *world
            .get::<C>(world.resource::<Spawned>().bones[bone])
            .expect("component")
    }

    pub fn position(&self, bone: usize) -> Vec3 {
        self.get::<Position>(bone).0
    }

    pub fn rotation(&self, bone: usize) -> Quat {
        self.get::<Rotation>(bone).0
    }

    pub fn speed(&self, bone: usize) -> f32 {
        self.get::<LinearVelocity>(bone).0.length()
    }

    /// Rotation of a bone relative to its parent.
    pub fn local(&self, bone: usize) -> Quat {
        let parent = SKELETON[bone].link.as_ref().expect("linked").parent;
        self.rotation(parent).inverse() * self.rotation(bone)
    }

    /// Angle between each joint and its target at the current tick: (worst, name of that bone).
    pub fn pose_error(&self) -> (f32, &'static str) {
        let rig = self.app.world().resource::<Rig>();
        let t = self.ticks() as f32 / self.hz as f32;
        (1..SKELETON.len())
            .map(|i| {
                (
                    self.local(i)
                        .angle_between(Quat::from_scaled_axis(rig.target(i, t))),
                    SKELETON[i].name,
                )
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .expect("joints")
    }

    /// How far each joint is beyond its limits, worst first element: (radians, bone name).
    pub fn limit_excess(&self) -> (f32, &'static str) {
        SKELETON
            .iter()
            .enumerate()
            .filter_map(|(i, b)| Some((i, b.name, b.link.as_ref()?.joint)))
            .map(|(i, name, joint)| {
                let q = self.local(i);
                let excess = match joint {
                    Joint::Ball { swing, twist } => {
                        let q = if q.w < 0.0 { -q } else { q };
                        let cone = (q * Vec3::Y).angle_between(Vec3::Y);
                        let roll = 2.0 * q.y.atan2(q.w);
                        (cone - swing).max(roll.abs() - twist)
                    }
                    Joint::Hinge { min, max } => {
                        let q = if q.w < 0.0 { -q } else { q };
                        let angle = 2.0 * q.x.atan2(q.w);
                        (min - angle).max(angle - max)
                    }
                };
                (excess.max(0.0), name)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .expect("joints")
    }

    /// An instantaneous world-space impulse (N s) on a bone, at an offset from its centre.
    pub fn hit(&mut self, bone: usize, impulse: Vec3, offset: Vec3) {
        let world = self.app.world_mut();
        let entity = world.resource::<Spawned>().bones[bone];
        let mut state = bevy::ecs::system::SystemState::<Query<Forces>>::new(world);
        let mut forces = state.get_mut(world).expect("query");
        let mut f = forces.get_mut(entity).expect("dynamic bone");
        let at = f.position() + offset;
        f.apply_linear_impulse_at_point(impulse, at);
    }
}
