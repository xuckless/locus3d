// A platform goes to and fro. What stands on it goes along.
use locus_script::*;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Metres a second.
const SPEED: f32 = 1.5;
/// For one way.
const TICKS: u32 = 120;

static NOW: AtomicU32 = AtomicU32::new(0);

fn tick(mine: &[Id], _dt: f32) {
    let way = match NOW.fetch_add(1, Relaxed) / TICKS % 2 {
        0 => 1.0,
        _ => -1.0,
    };
    for &id in mine {
        let now = velocity(id).unwrap();
        set_velocity(id, Velocity { linear: (0.0, 0.0, way * SPEED), ..now }).unwrap();
    }
}
script!(tick);
