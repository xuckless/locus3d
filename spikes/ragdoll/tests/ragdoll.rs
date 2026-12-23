//! Correctness of the active ragdoll over fixed tick counts. Durations are written as 60 Hz ticks
//! and scaled by the row's rate, so every rate simulates the same span.

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};
use ragdoll::*;

const RATES: [u32; 2] = [60, 120];

// Tolerances, radians. Chosen before the first run.
const HOLD: f32 = 0.10;
const LOOP: f32 = 0.20;
const LYING: f32 = 0.25;
const LIMIT_SETTLED: f32 = 0.05;
const LIMIT_HIT: f32 = 0.15;

fn sim(pelvis: Pelvis, swing: f32, hz: u32) -> Sim {
    Sim::new(Rig::new(pelvis, swing), hz, SUBSTEPS)
}

/// Runs tick by tick and returns the worst value of `measure` seen.
fn worst(
    sim: &mut Sim,
    ticks: u32,
    measure: impl Fn(&Sim) -> (f32, &'static str),
) -> (f32, &'static str) {
    let mut worst = (0.0, "none");
    for _ in 0..ticks {
        sim.run(1);
        let now = measure(sim);
        if now.0 > worst.0 {
            worst = now;
        }
    }
    worst
}

/// Runs every row at every rate and reports all failures together.
fn rows(check: impl Fn(u32, &dyn Fn(u32) -> u32) -> Vec<(String, f32, bool)>) {
    let mut failed = Vec::new();
    for hz in RATES {
        for (name, value, ok) in check(hz, &|ticks| ticks * hz / 60) {
            println!(
                "{hz} Hz  {name}: {value:.4}{}",
                if ok { "" } else { "  FAIL" }
            );
            if !ok {
                failed.push(format!("{hz} Hz {name}: {value:.4}"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

fn at_most(name: &str, (value, bone): (f32, &str), tolerance: f32) -> (String, f32, bool) {
    (
        format!("{name} ({bone}) <= {tolerance}"),
        value,
        value <= tolerance,
    )
}

#[test]
fn pinned_pose_is_reached() {
    rows(|hz, t| {
        [("hold", 0.0, HOLD), ("loop", 1.0, LOOP)]
            .map(|(name, swing, tolerance)| {
                let mut s = sim(Pelvis::Pinned, swing, hz);
                s.run(t(240));
                at_most(name, worst(&mut s, t(360), Sim::pose_error), tolerance)
            })
            .into()
    });
}

#[test]
fn joint_limits_hold() {
    rows(|hz, t| {
        [
            ("+x", Vec3::X),
            ("-x", -Vec3::X),
            ("+y", Vec3::Y),
            ("-y", -Vec3::Y),
            ("+z", Vec3::Z),
            ("-z", -Vec3::Z),
        ]
        .into_iter()
        .flat_map(|(name, axis)| {
            // Every joint is told to go far past its limit; hinges only see the x rows.
            let mut rig = Rig::new(Pelvis::Pinned, 0.0);
            for target in &mut rig.targets {
                target.bias = axis * 2.8;
            }
            let mut s = Sim::new(rig, hz, SUBSTEPS);
            s.run(t(240));
            let settled = worst(&mut s, t(120), Sim::limit_excess);
            s.hit(TORSO, Vec3::new(30.0, 0.0, -30.0), Vec3::Y * 0.1);
            let hit = worst(&mut s, t(120), Sim::limit_excess);
            [
                at_most(&format!("{name} settled"), settled, LIMIT_SETTLED),
                at_most(&format!("{name} hit"), hit, LIMIT_HIT),
            ]
        })
        .collect()
    });
}

#[test]
fn pose_recovers_from_a_torso_hit() {
    // (pelvis, impulse in N s, settle ticks, recovery budget, tolerance)
    let cases = [
        (Pelvis::Pinned, Vec3::new(0.0, 0.0, -150.0), 240, 120, HOLD),
        (Pelvis::Pinned, Vec3::new(150.0, 0.0, 0.0), 240, 120, HOLD),
        (Pelvis::Free, Vec3::new(40.0, 40.0, 0.0), 420, 300, LYING),
    ];
    rows(|hz, t| {
        cases
            .into_iter()
            .flat_map(|(pelvis, impulse, settle, budget, tolerance)| {
                let name = format!("{pelvis:?} {impulse}");
                let mut s = sim(pelvis, 0.0, hz);
                s.run(t(settle));
                let before = s.pose_error();
                let from = s.position(TORSO);
                s.hit(TORSO, impulse, Vec3::Y * 0.1);
                let mut moved: f32 = 0.0;
                let mut disturbed: f32 = 0.0;
                for _ in 0..t(budget) {
                    s.run(1);
                    moved = moved.max(s.position(TORSO).distance(from));
                    disturbed = disturbed.max(s.pose_error().0);
                }
                let after = worst(&mut s, t(60), Sim::pose_error);
                [
                    at_most(&format!("{name} before"), before, tolerance),
                    (format!("{name} moved >= 0.05 m"), moved, moved >= 0.05),
                    (
                        format!("{name} disturbed >= 0.05 rad"),
                        disturbed,
                        disturbed >= 0.05,
                    ),
                    at_most(&format!("{name} recovered"), after, tolerance),
                ]
            })
            .collect()
    });
}

/// A looping free ragdoll on the floor, hit from a different side every 300 ticks.
fn battered(hz: u32, ticks: u32, each: impl FnMut(&Sim)) -> Sim {
    let mut each = each;
    let mut s = sim(Pelvis::Free, 1.0, hz);
    let hits = [
        Vec3::new(60.0, 60.0, 0.0),
        Vec3::new(0.0, 120.0, 40.0),
        Vec3::new(-60.0, 40.0, -60.0),
    ];
    for tick in 0..ticks * hz / 60 {
        let period = 300 * hz / 60;
        if tick % period == period - 1 {
            s.hit(
                TORSO,
                hits[(tick / period) as usize % hits.len()],
                Vec3::Y * 0.1,
            );
        }
        s.run(1);
        each(&s);
    }
    s
}

#[test]
fn stays_finite_and_bounded_for_3000_ticks() {
    rows(|hz, _| {
        let (mut finite, mut speed, mut distance, mut excess) = (true, 0.0f32, 0.0f32, 0.0f32);
        battered(hz, 3000, |s| {
            for i in 0..SKELETON.len() {
                finite &= s.position(i).is_finite() && s.rotation(i).is_finite();
                speed = speed.max(s.speed(i));
                distance = distance.max(s.position(i).length());
            }
            excess = excess.max(s.limit_excess().0);
        });
        vec![
            ("finite".into(), f32::from(u8::from(finite)), finite),
            ("peak speed < 30 m/s".into(), speed, speed < 30.0),
            ("peak distance < 20 m".into(), distance, distance < 20.0),
            at_most("limit excess", (excess, "any"), LIMIT_HIT),
        ]
    });
}

#[test]
fn two_runs_are_bit_identical() {
    rows(|hz, _| {
        let state = || {
            let s = battered(hz, 1000, |_| {});
            (0..SKELETON.len())
                .flat_map(|i| {
                    s.position(i)
                        .to_array()
                        .into_iter()
                        .chain(s.rotation(i).to_array())
                })
                .map(f32::to_bits)
                .collect::<Vec<_>>()
        };
        let differing = state()
            .iter()
            .zip(state())
            .filter(|(a, b)| **a != *b)
            .count();
        vec![("differing floats".into(), differing as f32, differing == 0)]
    });
}

/// The rig works around this with `twist_axis = Z`; this states what the default should do.
#[test]
#[ignore = "fails on Avian 0.8.0: swing_limit does not bound the twist axis when it is the default Y"]
fn avian_swing_limit_bounds_the_default_twist_axis() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
        .insert_resource(Gravity::ZERO);
    app.finish();
    app.cleanup();
    let world = app.world_mut();
    let root = world.spawn((RigidBody::Static, Position::default())).id();
    let limb = world
        .spawn((
            RigidBody::Dynamic,
            Collider::capsule(0.05, 0.3),
            AngularVelocity(Vec3::Z),
            SleepingDisabled,
        ))
        .id();
    world.spawn(SphericalJoint::new(root, limb).with_swing_limits(-0.5, 0.5));
    // 1 rad/s for about 1.5 s: unbounded, it ends near 1.5 rad.
    for _ in 0..90 {
        app.update();
    }
    let swung =
        (app.world().get::<Rotation>(limb).expect("limb").0 * Vec3::Y).angle_between(Vec3::Y);
    assert!(swung <= 0.55, "swung {swung} rad past a 0.5 rad limit");
}
