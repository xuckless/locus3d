// Runs and jumps by the actions of input.json. A jump needs ground under the feet.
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
    let (right, forward) = value("move").unwrap();
    for &id in mine {
        let Some(place) = get::<Place>(id, "Transform").unwrap() else {
            continue;
        };
        let mut up = velocity(id).unwrap().linear.1;
        let ground = || cast(place.translation, (0.0, -1.0, 0.0), REACH, &[id]).unwrap();
        if pressed("jump").unwrap() && ground().is_some() {
            up = JUMP;
            info!("jump");
        }
        // What it bumps into must not tip it over.
        set(id, "Transform", json!({"rotation": [0, 0, 0, 1]})).unwrap();
        let (linear, angular) = ((right * SPEED, up, -forward * SPEED), (0.0, 0.0, 0.0));
        set_velocity(id, Velocity { linear, angular }).unwrap();
    }
}
script!(tick);
