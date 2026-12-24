//! Cloth in the engine, as the GPU has it. What the solver makes of it is tested in `crates/soft`.

mod common;

use bevy::prelude::*;
use common::Engine;
use locus_engine::cloth;
use serde_json::json;

/// Where the points of a flag are after these steps, without a camera and without wind.
fn flag(steps: &[u32]) -> Vec<Vec3> {
    let mut engine = Engine::with_gpu();
    engine.call(json!({"do": "new_scene"}));
    // Quite even, and upright: it has to find out itself to which side it falls.
    let flag = json!({
        "Shape": {"Plane": {"size": [1.5, 1.5]}},
        "Cloth": {"held": "Edge", "fine": 0.1},
        "Transform": {"translation": [0.75, 1.6, 0], "rotation": [0.5, 0.5, 0.5, 0.5]},
    });
    engine.call(json!({"do": "spawn", "components": flag}));
    engine.call(json!({"do": "pause"}));
    for ticks in steps {
        engine.call(json!({"do": "step", "ticks": ticks}));
    }
    engine.0.update();
    let world = engine.0.world_mut();
    let mut flags = world.query_filtered::<Entity, With<cloth::Cloth>>();
    let entity = flags.single(world).unwrap();
    cloth::places(&mut engine.0, entity)
}

#[test]
fn a_flag_falls_the_same_however_it_is_stepped() {
    let at_once = flag(&[240]);
    let far = at_once.iter().map(|at| at.x).fold(f32::MIN, f32::max);
    assert_eq!(at_once.len(), 256);
    assert!(far < 1.2, "it hangs in folds and not out to {far}");
    assert!(at_once == flag(&[4; 60]), "it depends on the frames");
}
