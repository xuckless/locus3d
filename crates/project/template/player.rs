// Walks, jumps and crouches by the actions of input.json. Forward is away from the camera.
use locus_script::*;

/// The field that this script reads of the camera's Orbit.
#[derive(serde::Deserialize)]
struct Orbit {
    yaw: f32,
}

fn tick(mine: &[Id], _dt: f32) {
    let camera = query(&["Follow", "Orbit"], &[]).unwrap()[0];
    let heading = get::<Orbit>(camera, "Orbit").unwrap().unwrap().yaw;
    let steer = json!({
        "go": value("move").unwrap(),
        "heading": heading,
        "jump": pressed("jump").unwrap(),
        "crouch": down("crouch").unwrap(),
    });
    for &id in mine {
        set(id, "Steer", steer.clone()).unwrap();
    }
}
script!(tick);
