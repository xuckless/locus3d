// Runs with W, A, S and D, and jumps with Space when there is ground under the feet.
use locus_script::*;

/// Metres a second.
const SPEED: f32 = 5.0;
const JUMP: f32 = 6.0;
/// From the middle of the body to just under its feet, in metres.
const REACH: f32 = 1.0;

/// The fields that this script reads of a Transform.
#[derive(serde::Deserialize)]
struct Place {
    translation: Vec3,
}

fn tick(mine: &[Id], _dt: f32) {
    let held = |key| f32::from(u8::from(down(key).unwrap()));
    for &id in mine {
        let Some(place) = get::<Place>(id, "Transform").unwrap() else {
            continue;
        };
        let x = held("KeyD") - held("KeyA");
        let z = held("KeyS") - held("KeyW");
        let pace = SPEED / x.hypot(z).max(1.0);
        let mut up = velocity(id).unwrap().linear.1;
        let ground = || cast(place.translation, (0.0, -1.0, 0.0), REACH, &[id]).unwrap();
        if pressed("Space").unwrap() && ground().is_some() {
            up = JUMP;
            info!("jump");
        }
        // What it bumps into must not tip it over.
        set(id, "Transform", json!({"rotation": [0, 0, 0, 1]})).unwrap();
        let (linear, angular) = ((x * pace, up, z * pace), (0.0, 0.0, 0.0));
        set_velocity(id, Velocity { linear, angular }).unwrap();
    }
}
script!(tick);
