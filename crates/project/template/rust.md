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
        // It counts from the entity above.
        let Some(transform) = get::<Place>(id, "Transform").unwrap() else { continue };
        let (right, up, back) = transform.translation;
        let (x, y, z) = place(id).unwrap(); // in the world
        set(id, "Transform", json!({"translation": [right, up + dt, back]})).unwrap(); // the other fields stay
        add(id, json!({"PointLight": {"intensity": 5000}})).unwrap();
        remove(id, &["PointLight"]).unwrap();

        let ball = json!({"Shape": {"Sphere": {"radius": 0.1}}, "Solid": "AsSeen", "RigidBody": "Dynamic"});
        let ball = spawn(ball, None).unwrap(); // or Some(parent)
        push(ball, (0.0, 1.0, 0.0)).unwrap(); // an impulse
        despawn(ball).unwrap();

        if get::<Value>(id, "AnimationGraph").unwrap().is_some() {
            animate(id, &[("speed", 1.5), ("strike", 1.0)]).unwrap(); // its parameters
            let state = get::<Value>(id, "AnimationState").unwrap().unwrap_or_default();
            info!("{}", state["layers"][0]["playing"][0]["state"]);
        }

        let now = velocity(id).unwrap(); // of a body, metres a second
        set_velocity(id, Velocity { linear: (0.0, now.linear.1, 0.0), ..now }).unwrap();
        // The first Solid hit within 2 metres, but for the entity itself.
        if let Some(below) = cast((x, y, z), (0.0, -1.0, 0.0), 2.0, &[id]).unwrap() {
            let name = get::<String>(below.entity, "Name").unwrap();
            info!("on {name:?} {:?} {:?} {}", below.point, below.normal, below.distance);
        }
    }

    let (right, forward) = value("move").unwrap(); // of an action of input.json; the second is 0 if it has one axis
    if down("jump").unwrap() { info!("held") } // also a key by its place, "KeyW", or "MouseLeft"
    if pressed("jump").unwrap() { rumble(1.0, 0.5, 0.2).unwrap() } // went down since the last tick; motors, seconds
    let up = (0.0, 1.0, 0.0);
    if pressed("jump").unwrap() { burst("effects/dust.effect.json", up, up).unwrap() } // particles, once, at a place along a direction
    if pressed("jump").unwrap() { play_sound("sounds/jump.wav", Some(up), json!({"volume": 0.5, "chance": 0.1})).unwrap() } // None: everywhere
    if released("jump").unwrap() { set_volume("Music", 0.5).unwrap() } // or "Effects", "Voices", "All"
    if released("jump").unwrap() { use_context("walking", true).unwrap() } // turns a context of input.json on or off
    let moved = pointer().unwrap(); // pixels right and down since the last tick

    if pressed("F2").unwrap() { use_language(Some("de")).unwrap() } // the player's own, by its file in locales/; None: the system's
    if pressed("F2").unwrap() { info!("{}", translate("coins", json!({"coins": 3})).unwrap()) } // a Label does it by its `key`

    if pressed("F5").unwrap() { save_game("quick", json!({"ticks": ticks})).unwrap() } // after this tick; for a menu
    if pressed("F9").unwrap() && saved_games().unwrap().iter().any(|game| game["name"] == "quick") {
        load_game("quick").unwrap();
    }
    if pressed("Delete").unwrap() { delete_game("quick").unwrap() }

    let lights = query(&["DirectionalLight", "Transform"], &[]).unwrap(); // ids of those that have all of these
    let scenery = query(&["Shape"], &["Script"]).unwrap(); // that have the first, not the second
    info!("{ticks} {right} {forward} {moved:?} {lights:?} {scenery:?}"); // also warn! and error!

    let numbers = read_transforms(mine).unwrap(); // fast for thousands: 10 numbers each, translation, rotation, scale
    write_transforms(mine, &numbers).unwrap();

    for id in query(&["Persona"], &[]).unwrap() {
        if ticks == 1 {
            ask(id, json!({"text": "Who goes there?", "by": "player"})).unwrap(); // its Dialogue has the answer, later
        }
    }
    for &id in mine {
        emit(id, "ticked", json!({"ticks": ticks})).unwrap(); // calls what its Connections say
    }
}

// For a saved game: what no component holds, for each entity, and the same given back.
fn saving(_this: Id, _data: Value, _from: Id) -> u32 {
    TICKS.load(Relaxed)
}
fn loading(_this: Id, ticks: u32, _from: Id) {
    TICKS.store(ticks, Relaxed);
}

// For a signal: the entity that hears it, the data as any type that serde reads, and the one that emitted it.
fn heard(this: Id, data: Value, from: Id) {
    info!("{this} {data} {from}");
}
// For a `call` in a behaviour file: true or nothing is done, false failed, "running" asks for more time.
fn strike(this: Id, data: Value, _from: Id) -> Value {
    if data["first"] == true {
        animate(this, &[("strike", 1.0)]).unwrap();
    }
    if data["seconds"].as_f64() > Some(0.6) { json!(true) } else { json!("running") }
}
script!(tick, saving, loading, heard, strike); // the tick, then every function for signals, behaviours and saved games
```

There are no files, threads, clocks or other crates. A tick that takes more than 2 seconds is ended.