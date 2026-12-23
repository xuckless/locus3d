//! Drifts every enemy along Z. Edit SPEED while the engine runs.
use script_sdk::ecs;

const SPEED: f32 = 1.0;

fn tick(dt: f32) {
    let enemies = ecs::query(&["Enemy".to_owned()]).unwrap();
    let mut t = ecs::read_transforms(&enemies).unwrap();
    for entity in t.chunks_exact_mut(10) {
        entity[2] += SPEED * dt;
    }
    ecs::write_transforms(&enemies, &t).unwrap();
}

script_sdk::script!(tick);
