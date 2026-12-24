//! Cloth in the engine, as the GPU has it. What the solver makes of it is tested in `crates/soft`.

mod common;

use bevy::prelude::*;
use common::Engine;
use locus_engine::cloth;
use locus_protocol::Id;
use serde_json::{Value, json};

struct Stage {
    engine: Engine,
    flag: Id,
}

impl Stage {
    /// A flag, without a camera and without wind.
    fn new() -> Self {
        let mut engine = Engine::with_gpu();
        engine.call(json!({"do": "new_scene"}));
        // Quite even, and upright: it has to find out itself to which side it falls.
        let flag = engine.spawn(json!({
            "Shape": {"Plane": {"size": [1.5, 1.5]}},
            "Cloth": {"held": "Edge", "fine": 0.1},
            "Transform": {"translation": [0.75, 1.6, 0], "rotation": [0.5, 0.5, 0.5, 0.5]},
        }));
        engine.call(json!({"do": "pause"}));
        Self { engine, flag }
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn put(&mut self, id: Id, to: Value) {
        self.engine.call(json!({"do": "set", "id": id, "component": "Transform", "path": "translation", "value": to}));
    }

    /// Where the points of the flag are.
    fn places(&mut self) -> Vec<Vec3> {
        self.engine.0.update();
        let world = self.engine.0.world_mut();
        let mut flags = world.query_filtered::<Entity, With<cloth::Cloth>>();
        let entity = flags.single(world).unwrap();
        cloth::places(&mut self.engine.0, entity)
    }
}

fn apart(one: &[Vec3], other: &[Vec3]) -> f32 {
    let far = one.iter().zip(other).map(|(a, b)| a.distance(*b));
    far.fold(0.0, f32::max)
}

#[test]
fn a_flag_falls_the_same_however_it_is_stepped() {
    let [at_once, in_parts] = [vec![240], vec![4; 60]].map(|steps| {
        let mut stage = Stage::new();
        steps.into_iter().for_each(|ticks| stage.step(ticks));
        stage.places()
    });
    let far = at_once.iter().map(|at| at.x).fold(f32::MIN, f32::max);
    assert_eq!(at_once.len(), 256);
    assert!(far < 1.2, "it hangs in folds and not out to {far}");
    assert!(at_once == in_parts, "it depends on the frames");
}

#[test]
fn it_sleeps_when_all_is_still_and_is_whole_where_it_is_put() {
    let mut stage = Stage::new();
    stage.step(700);
    let asleep = stage.places();
    stage.step(1);
    assert!(stage.places() == asleep, "it sleeps");
    let flag = stage.flag;
    stage.put(flag, json!([500.75, 1.6, 0]));
    stage.step(1);
    let there: Vec<Vec3> = asleep.iter().map(|at| *at + Vec3::X * 500.0).collect();
    let far = apart(&stage.places(), &there);
    assert!(far < 0.01, "it hangs there as it did, but for {far}");
    stage.step(700);
    let asleep = stage.places();
    let ball = json!({"Shape": {"Sphere": {"radius": 0.3}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": [500, 0.8, 0]}});
    stage.engine.spawn(ball);
    stage.step(30);
    let far = apart(&stage.places(), &asleep);
    assert!(far > 0.1, "a ball wakes it: {far}");
}
