//! Prints tracking and limit metrics for each tick rate and substep count, and per-joint detail.
//! `cargo run --example report`

use bevy::prelude::*;
use ragdoll::*;

/// Worst pose error over 6 s after 4 s of settling.
fn tracking(swing: f32, hz: u32, substeps: u32) -> (f32, &'static str) {
    let mut s = Sim::new(Rig::new(Pelvis::Pinned, swing), hz, substeps);
    s.run(4 * hz);
    (0..6 * hz)
        .map(|_| {
            s.run(1);
            s.pose_error()
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .expect("ticks")
}

fn limits(axis: Vec3, hz: u32, substeps: u32) {
    let mut rig = Rig::new(Pelvis::Pinned, 0.0);
    rig.targets.iter_mut().for_each(|t| t.bias = axis * 2.8);
    let mut s = Sim::new(rig, hz, substeps);
    s.run(4 * hz);
    let settled = s.limit_excess();
    s.hit(TORSO, Vec3::new(30.0, 0.0, -30.0), Vec3::Y * 0.1);
    let mut hit = (0.0, "none", 0);
    for tick in 0..2 * hz {
        s.run(1);
        let (value, bone) = s.limit_excess();
        if value > hit.0 {
            hit = (value, bone, tick);
        }
    }
    println!("  limits {axis}: settled {settled:?}, after hit (excess, bone, tick) {hit:?}");
}

/// Peak body speed and pose error over 4 s of a ragdoll that has lain on the floor for 6 s.
fn lying(hz: u32, substeps: u32) -> (f32, f32) {
    let mut s = Sim::new(Rig::new(Pelvis::Free, 0.0), hz, substeps);
    s.run(6 * hz);
    (0..4 * hz).fold((0.0, 0.0), |(speed, error): (f32, f32), _| {
        s.run(1);
        let fastest = (0..SKELETON.len())
            .map(|i| s.speed(i))
            .fold(speed, f32::max);
        (fastest, error.max(s.pose_error().0))
    })
}

fn main() {
    for (hz, substeps) in [
        (60, 6),
        (60, 12),
        (60, 20),
        (120, 6),
        (120, 12),
        (60, 2),
        (30, 6),
    ] {
        let (speed, error) = lying(hz, substeps);
        println!(
            "{hz} Hz, {substeps} substeps, lying: peak speed {speed:.3} m/s, peak error {error:.3} rad"
        );
        println!(
            "{hz} Hz, {substeps} substeps: hold {:?}, loop {:?}",
            tracking(0.0, hz, substeps),
            tracking(1.0, hz, substeps)
        );
        for axis in [Vec3::Y, Vec3::Z, -Vec3::Z] {
            limits(axis, hz, substeps);
        }
    }
}
