//! Moves every enemy along Z: two calls per entity.
use script_sdk::ecs;

fn tick(dt: f32) {
    for enemy in ecs::query(&["Enemy".to_owned()]).unwrap() {
        let mut t = ecs::get_transform(enemy).unwrap();
        t.translation.z += dt;
        ecs::set_transform(enemy, t).unwrap();
    }
}

script_sdk::script!(tick);
