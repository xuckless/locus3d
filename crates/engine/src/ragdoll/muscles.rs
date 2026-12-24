//! What moves the pieces of a ragdoll within a tick: muscles that turn each piece to its pose, a hold on the whole that
//! keeps it on its feet, and the ends of its joints. All of it works in every substep, or light bones spin up
//! (`spikes/ragdoll`).
//!
//! The ends are our own, as those of Avian 0.8 measure a swing on the wrong axis and distort a twist at large swings. They
//! take away the speed that goes on past an end, and never push harder than `BACK`: corrections of the place, which is how
//! Avian's joints work, throw the body about when a joint is suddenly far past its end. The error that a muscle turns away
//! follows bevy_animation_graph's ragdoll (ragdoll/relative_kinematic_body.rs, MIT or Apache-2.0, mbrea-c and
//! contributors), and its step Avian's own motors.

use std::f32::consts::TAU;

use avian3d::dynamics::integrator::IntegrationSystems;
use avian3d::dynamics::solver::schedule::{SubstepSchedule, SubstepSolverSystems};
use avian3d::dynamics::solver::solver_body::{SolverBodies, SolverBody, SolverBodyIndex};
use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Puppet, RagdollState};
use crate::ids::SceneId;

pub fn plugin(app: &mut App) {
    app.init_resource::<Teams>()
        .add_systems(
            PhysicsSchedule,
            brace
                .after(SolverSystems::PreSubstep)
                .before(SolverSystems::Substep),
        )
        .add_systems(
            SubstepSchedule,
            (pull, stop)
                .chain()
                .after(IntegrationSystems::Velocity)
                .before(SubstepSolverSystems::WarmStart),
        );
}

/// A turn as one that bends (about X) and goes to the side (about Z), and one before it about the length (Y).
pub fn bend_and_twist(turn: Quat) -> Vec3 {
    let turn = if turn.w < 0.0 { -turn } else { turn };
    let twist = Quat::from_xyzw(0.0, turn.y, 0.0, turn.w);
    let twist = if twist.length_squared() > 1e-9 {
        twist.normalize()
    } else {
        Quat::IDENTITY
    };
    let swing = (turn * twist.inverse()).to_scaled_axis();
    vec3(swing.x, 2.0 * twist.y.atan2(twist.w), swing.z)
}

/// The turn that does so.
fn bent_and_twisted(by: Vec3) -> Quat {
    Quat::from_scaled_axis(vec3(by.x, 0.0, by.z)) * Quat::from_rotation_y(by.y)
}

/// How the muscles work in a state.
struct Tone {
    /// How fast they get to the pose, in cycles a second.
    pace: f32,
    /// A share of the strength.
    force: f32,
    /// How strongly the whole is held where the animation has it, in times its weight, on top of its weight. Of that it
    /// carries all, or down to a half when it is weak.
    hold: f32,
}

fn tone(state: RagdollState) -> Tone {
    match state {
        RagdollState::Driven => Tone {
            pace: 6.0,
            force: 1.0,
            hold: 0.6,
        },
        RagdollState::GettingUp => Tone {
            pace: 5.0,
            force: 1.0,
            hold: 2.0,
        },
        RagdollState::Limp | RagdollState::Animated => Tone {
            pace: 0.0,
            // Only the friction of the joints: it holds what is slow, and gives way to a weight.
            force: 0.06,
            hold: 0.0,
        },
    }
}

/// How much a muscle can do, in newton metres for each kilogram that hangs on its joint.
const TORQUE: f32 = 15.0;
/// How much faster a blow makes one piece at most, in metres a second.
const TAKES: f32 = 6.0;
/// How fast the hold gets the hips to their place, in cycles a second, and how fast it can turn them, in radians a second
/// each second.
const HOLD_PACE: f32 = 1.2;
const HOLD_TURN: f32 = 60.0;

#[derive(Clone, Copy)]
struct Member {
    index: SolverBodyIndex,
    /// Its centre of mass, and how it is turned, before the substeps.
    at: Vec3,
    turn: Quat,
    mass: f32,
    inertia: Mat3,
}

struct Muscle {
    above: usize,
    below: usize,
    /// How far it should bend and twist, as `bend_and_twist` has it, and how fast it turns as the one above sees it.
    goal: Vec3,
    rate: Vec3,
    most: f32,
    joint: [Quat; 2],
    min: Vec3,
    max: Vec3,
}

struct Team {
    members: Vec<Member>,
    muscles: Vec<Muscle>,
    tone: Tone,
    strength: f32,
    /// Where the hips should be, how they should be turned, and how fast both change.
    hips: Vec3,
    turn: Quat,
    velocity: Vec3,
    spin: Vec3,
}

impl Team {
    /// How a member is turned now.
    fn turned(&self, solver: &SolverBodies, of: usize) -> Quat {
        let Member { index, turn, .. } = self.members[of];
        solver
            .get(index)
            .map_or(turn, |body| body.delta_rotation * turn)
    }

    /// How fast the lower side of a joint turns against the upper one.
    fn spins(&self, solver: &SolverBodies, muscle: &Muscle) -> Option<Vec3> {
        let spin = |of: usize| Some(solver.get(self.members[of].index)?.angular_velocity);
        Some(spin(muscle.below)? - spin(muscle.above)?)
    }

    /// Turns the lower side of a joint one way and the upper one the other.
    fn twist(&self, solver: &mut SolverBodies, muscle: &Muscle, impulse: Vec3) {
        for (of, impulse) in [(muscle.below, impulse), (muscle.above, -impulse)] {
            let index = self.members[of].index;
            if let Some(inertia) = solver.get_inertia(index) {
                let change = inertia.effective_inv_angular_inertia() * impulse;
                let body = solver.get_mut(index).expect("has an inertia");
                body.angular_velocity += change;
            }
        }
    }
}

/// All that lie or are driven in this tick, lowest id first.
#[derive(Resource, Default)]
struct Teams(Vec<Team>);

type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        &'static Position,
        &'static Rotation,
        &'static SolverBodyIndex,
        &'static ComputedMass,
        &'static ComputedCenterOfMass,
        &'static ComputedAngularInertia,
    ),
>;

/// What a turn of all of these together about a point weighs.
fn weighs<'a>(members: impl Iterator<Item = &'a Member>, about: Vec3) -> Mat3 {
    members.fold(Mat3::ZERO, |sum, member| {
        let out = member.at - about;
        let far = Mat3::from_diagonal(Vec3::splat(out.length_squared()))
            - Mat3::from_cols(out * out.x, out * out.y, out * out.z);
        sum + member.inertia + far * member.mass
    })
}

/// Works out once a tick what stays nearly the same in its substeps, and gives the hits.
fn brace(
    mut puppets: Query<(&SceneId, &mut Puppet)>,
    bodies: Bodies,
    mut solver: ResMut<SolverBodies>,
    mut teams: ResMut<Teams>,
) {
    teams.0.clear();
    let mut all: Vec<_> = puppets.iter_mut().collect();
    all.sort_unstable_by_key(|(id, _)| id.0);
    for (_, mut puppet) in all {
        let puppet = &mut *puppet;
        let hits = std::mem::take(&mut puppet.hits);
        let found: Vec<_> = (puppet.bodies.iter())
            .map_while(|body| bodies.get(*body).ok())
            .collect();
        // Asleep, or not there.
        if found.is_empty() || found.len() < puppet.bodies.len() {
            continue;
        }
        let mut members = Vec::new();
        for (position, rotation, index, mass, center, inertia) in found {
            let at = position.0 + rotation.0 * center.0;
            members.push(Member {
                index: *index,
                at,
                turn: rotation.0,
                mass: mass.value(),
                inertia: inertia.rotated(rotation.0).value().to_mat3(),
            });
        }
        let pieces = &puppet.body.pieces;
        for (piece, mut impulse, mut point) in hits {
            // What is hit takes as much as it can, and passes the rest on through its joint.
            for piece in std::iter::successors(Some(piece), |piece| pieces[*piece].above) {
                let member = &members[piece];
                let most = pieces[piece]
                    .above
                    .map_or(f32::MAX, |_| member.mass * TAKES);
                let taken = impulse.clamp_length_max(most);
                if let Some(body) = solver.get_mut(member.index) {
                    body.linear_velocity += taken / member.mass;
                    body.angular_velocity +=
                        member.inertia.inverse() * (point - member.at).cross(taken);
                }
                impulse -= taken;
                point = puppet.shown[piece].at.translation.into();
            }
        }
        let hangs_on = |piece: usize, top: usize| {
            let mut line = std::iter::successors(Some(piece), |piece| pieces[*piece].above);
            line.any(|piece| piece == top)
        };
        let muscles = pieces.iter().enumerate().filter_map(|(below, piece)| {
            let above = piece.above?;
            let hangs = (0..members.len()).filter(|index| hangs_on(*index, below));
            let mass: f32 = hangs.map(|index| members[index].mass).sum();
            let [upper, lower] = [above, below].map(|index| &puppet.target[index]);
            let into = upper.at.rotation.inverse();
            Some(Muscle {
                above,
                below,
                goal: bend_and_twist(
                    piece.joint[0].inverse() * into * lower.at.rotation * piece.joint[1],
                )
                .clamp(piece.min, piece.max),
                rate: into * (lower.spin - upper.spin),
                most: mass * TORQUE,
                joint: piece.joint,
                min: piece.min,
                max: piece.max,
            })
        });
        let hips = &puppet.target[0];
        let center = bodies.get(puppet.bodies[0]).expect("found above").4.0;
        teams.0.push(Team {
            muscles: muscles.collect(),
            members,
            tone: tone(puppet.state),
            strength: puppet.strength,
            hips: hips.at * center,
            turn: hips.at.rotation,
            velocity: hips.velocity,
            spin: hips.spin,
        });
    }
}

/// The change of a speed that a spring makes in a step, worked out such that it can't overshoot.
fn spring(left: Vec3, faster: Vec3, pace: f32, step: f32) -> Vec3 {
    let pace = TAU * pace;
    let drag = 2.0 * pace;
    (left * pace * pace + faster * drag) * step / (1.0 + drag * step + pace * pace * step * step)
}

/// The turn from one to the other, the short way.
fn between(from: Quat, to: Quat) -> Vec3 {
    let turn = to * from.inverse();
    let turn = if turn.w < 0.0 { -turn } else { turn };
    turn.to_scaled_axis()
}

fn pull(
    teams: Res<Teams>,
    time: Res<Time>,
    gravity: Res<Gravity>,
    mut solver: ResMut<SolverBodies>,
) {
    /// So much of the way at once is as good as straight, in radians.
    const NEAR: f32 = 0.3;
    let step = time.delta_secs();
    for team in &teams.0 {
        let Team { members, tone, .. } = team;
        if tone.hold > 0.0 {
            let bodies: Vec<(&Member, SolverBody)> = (members.iter())
                .filter_map(|member| Some((member, solver.get(member.index)?.clone())))
                .collect();
            let mass: f32 = members.iter().map(|member| member.mass).sum();
            // It goes by how all of it moves: the hips alone twitch the other way, and it would be wound up by that.
            let mean = |of: &dyn Fn(&Member, &SolverBody) -> Vec3| {
                let sum: Vec3 = (bodies.iter())
                    .map(|(one, body)| of(one, body) * one.mass)
                    .sum();
                sum / mass
            };
            let center = mean(&|one, _| one.at);
            let velocity = mean(&|_, body| body.linear_velocity);
            let swing: Vec3 = (bodies.iter())
                .map(|(one, body)| {
                    one.inertia * body.angular_velocity
                        + (one.at - center).cross(body.linear_velocity * one.mass)
                })
                .sum();
            let spin = weighs(members.iter(), center).inverse() * swing;
            let hips = members[0].at
                + bodies
                    .first()
                    .map_or(Vec3::ZERO, |hips| hips.1.delta_position);
            let weight = gravity.0.length();
            let pushed = spring(team.hips - hips, team.velocity - velocity, HOLD_PACE, step)
                .clamp_length_max(tone.hold * weight * team.strength * step)
                - gravity.0 * step * (0.5 + 0.5 * team.strength).min(1.0);
            let left = between(team.turned(&solver, 0), team.turn);
            let turn = spring(left, team.spin - spin, HOLD_PACE, step)
                .clamp_length_max(HOLD_TURN * team.strength * step);
            // On all of it at once, as if it were stiff: the joints have nothing to put right then.
            for member in members {
                if let Some(body) = solver.get_mut(member.index) {
                    body.linear_velocity += pushed + turn.cross(member.at - center);
                    body.angular_velocity += turn;
                }
            }
        }
        for muscle in &team.muscles {
            let Some(spins) = team.spins(&solver, muscle) else {
                continue;
            };
            let frame = team.turned(&solver, muscle.above);
            let turned = team.turned(&solver, muscle.below);
            let [upper, lower] = [frame * muscle.joint[0], turned * muscle.joint[1]];
            // Straight on in how far it bends and twists. The shortest turn may lead through what the joint can't do, as
            // from over the head to behind the back, and there the muscle would tear at the joint's end.
            let now = bend_and_twist(upper.inverse() * lower);
            let way = muscle.goal - now;
            let part = NEAR / way.length().max(NEAR);
            let left = between(lower, upper * bent_and_twisted(now + way * part)) / part;
            let rate = if tone.pace > 0.0 {
                frame * muscle.rate
            } else {
                Vec3::ZERO
            };
            // Just what brings the two bones to the speed that they should have. An impulse meant for all that hangs on the
            // joint would turn a bent arm about its own length, where it is light, and wind it up.
            let should = left * TAU * tone.pace / 2.0 + rate - spins;
            let ease = [muscle.above, muscle.below]
                .map(|of| solver.get_inertia(team.members[of].index))
                .into_iter()
                .flatten()
                .fold(Mat3::ZERO, |sum, inertia| {
                    sum + Mat3::from(inertia.effective_inv_angular_inertia())
                });
            let most = muscle.most * tone.force * team.strength * step;
            let impulse = (ease.inverse() * should).clamp_length_max(most);
            team.twist(&mut solver, muscle, impulse);
        }
    }
}

/// Joints go to their ends and no farther.
fn stop(teams: Res<Teams>, mut solver: ResMut<SolverBodies>) {
    /// How fast one that is past its end comes back, in radians a second for each radian, and at most.
    const BACK: [f32; 2] = [400.0, 20.0];
    /// So far past it a joint is left alone, or one that lies on its end trembles.
    const SLACK: f32 = 0.03;
    /// Beyond this a swing has no side, in radians.
    const FAR: f32 = 2.6;
    /// In radians.
    const NUDGE: f32 = 1e-3;
    for team in &teams.0 {
        for muscle in &team.muscles {
            // Swing and twist one after the other, as they are about different axes.
            for part in [vec3(1.0, 0.0, 1.0), Vec3::Y] {
                let upper = team.turned(&solver, muscle.above) * muscle.joint[0];
                let lower = team.turned(&solver, muscle.below) * muscle.joint[1];
                let measure = |lower: Quat| bend_and_twist(upper.inverse() * lower);
                let now = measure(lower);
                let within = (now.clamp(muscle.min, muscle.max) * part).clamp_length_max(FAR);
                let over = now * part - within;
                let (Some(way), Some(spins)) = (over.try_normalize(), team.spins(&solver, muscle))
                else {
                    continue;
                };
                // Which turn takes it farther over: when it is swung far, that is not about the bone or a side of it.
                let axis = Vec3::from(Vec3::AXES.map(|axis| {
                    let nudged = measure(Quat::from_scaled_axis(axis * NUDGE) * lower);
                    (nudged - now).dot(way) / NUDGE
                }));
                // As an angle about that axis.
                let much = axis.length().max(1e-3);
                let (axis, past) = (axis / much, (over.length() - SLACK) / much);
                let faster = spins.dot(axis) + (past * BACK[0]).clamp(0.0, BACK[1]);
                if faster > 0.0 {
                    let ease = [muscle.above, muscle.below].map(|of| {
                        let inertia = solver.get_inertia(team.members[of].index);
                        inertia.map_or(0.0, |inertia| {
                            axis.dot(inertia.effective_inv_angular_inertia() * axis)
                        })
                    });
                    team.twist(&mut solver, muscle, -axis * faster / (ease[0] + ease[1]));
                }
            }
        }
    }
}
