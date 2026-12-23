//! Moves every enemy along Z: one call each way for all transforms.
use script_sdk::ecs;

fn tick(dt: f32) {
    let enemies = ecs::query(&["Enemy".to_owned()]).unwrap();
    let mut t = ecs::read_transforms(&enemies).unwrap();
    for entity in t.chunks_exact_mut(10) {
        entity[2] += dt;
    }
    ecs::write_transforms(&enemies, &t).unwrap();
}

script_sdk::script!(tick);
