A script is one `.rs` file that uses `locus_script` and serde, compiled by the engine; that needs `rustup target add wasm32-unknown-unknown` once. It runs for the entities whose `Script` component names it, 60 times a second, and a saved change takes over while the game runs. Every function once; each gives a `Result` whose error says what would have worked, and a panic ends the script with that text and its line:

```rs
use locus_script::*;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

// Lives until Stop, or until the file changes.
static TICKS: AtomicU32 = AtomicU32::new(0);

// The fields you need of a component; the JSON of the `types` command, not Bevy's type.
#[derive(serde::Deserialize)]
struct Place {
    translation: Vec3,
}

fn tick(mine: &[Id], dt: f32) {
    let ticks = TICKS.fetch_add(1, Relaxed) + 1;
    for &id in mine {
        let Some(place) = get::<Place>(id, "Transform").unwrap() else { continue };
        let (x, y, z) = place.translation;
        set(id, "Transform", json!({"translation": [x, y + dt, z]})).unwrap(); // the other fields stay
        add(id, json!({"PointLight": {"intensity": 5000}})).unwrap();
        remove(id, &["PointLight"]).unwrap();

        let ball = json!({"Shape": {"Sphere": {"radius": 0.1}}, "Solid": "AsSeen", "RigidBody": "Dynamic"});
        let ball = spawn(ball, None).unwrap(); // or Some(parent)
        push(ball, (0.0, 1.0, 0.0)).unwrap(); // an impulse
        despawn(ball).unwrap();

        let now = velocity(id).unwrap(); // of a body, metres a second
        set_velocity(id, Velocity { linear: (0.0, now.linear.1, 0.0), ..now }).unwrap();
        // The first Solid hit within 2 metres, but for the entity itself.
        if let Some(below) = cast((x, y, z), (0.0, -1.0, 0.0), 2.0, &[id]).unwrap() {
            let name = get::<String>(below.entity, "Name").unwrap();
            info!("on {name:?} {:?} {:?} {}", below.point, below.normal, below.distance);
        }
    }

    // Named by place on the keyboard; also "MouseLeft".
    if down("KeyW").unwrap() { info!("held") }
    if pressed("KeyW").unwrap() { info!("went down since the last tick") }
    if released("KeyW").unwrap() { info!("was let go since the last tick") }
    let (right, downwards) = pointer().unwrap(); // pixels since the last tick

    let lights = query(&["DirectionalLight", "Transform"], &[]).unwrap(); // ids of those that have all of these
    let scenery = query(&["Shape"], &["Script"]).unwrap(); // that have the first, not the second
    info!("{ticks} {right} {downwards} {lights:?} {scenery:?}"); // also warn! and error!

    let numbers = read_transforms(mine).unwrap(); // fast for thousands: 10 numbers each, translation, rotation, scale
    write_transforms(mine, &numbers).unwrap();
}
script!(tick);
```

There are no files, threads, clocks or other crates. A tick that takes more than 2 seconds is ended.