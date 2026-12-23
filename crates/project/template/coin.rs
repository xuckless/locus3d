// A coin turns, and is gone when the player touches it.
use locus_script::*;
use std::sync::Mutex;

static ANGLE: Mutex<f32> = Mutex::new(0.0);

fn tick(mine: &[Id], dt: f32) {
    let mut angle = ANGLE.lock().unwrap();
    *angle += dt;
    let (sin, cos) = (*angle / 2.0).sin_cos();
    for &id in mine {
        set(id, "Transform", json!({"rotation": [0.0, sin, 0.0, cos]})).unwrap();
    }
}

/// For the signal "touched", as the coin's Connections say.
fn take(this: Id, other: Id, _from: Id) {
    if get::<String>(other, "Name").unwrap().as_deref() != Some("Player") {
        return;
    }
    info!("took a coin");
    despawn(this).unwrap();
}
script!(tick, take);
