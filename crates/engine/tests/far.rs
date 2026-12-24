//! 100 km from the middle all is as exact as there, and the world outside keeps its numbers.

mod common;

use std::fs;

use bevy::prelude::*;
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{Hit, Id, Mode, Reply};
use serde_json::{Value, json};

fn put(engine: &mut Engine, parent: Id, components: Value) -> Id {
    match engine.call(json!({"do": "spawn", "parent": parent, "components": components})) {
        Reply::Spawned(id) => id,
        other => panic!("{other:?}"),
    }
}

fn cast(engine: &mut Engine, from: [f32; 3]) -> Option<Hit> {
    match engine.call(json!({"do": "cast", "from": from, "direction": [0, -1, 0]})) {
        Reply::Hit(hit) => hit,
        other => panic!("{other:?}"),
    }
}

fn at(engine: &mut Engine, id: Id) -> Vec3 {
    let transform = engine.get(id).components["Transform"].clone();
    let along = |index: usize| transform["translation"][index].as_f64().unwrap() as f32;
    vec3(along(0), along(1), along(2))
}

const KM100: f32 = 102_400.0;

#[test]
fn bodies_fall_far_away_as_they_do_in_the_middle() {
    let run = |x: f32| {
        let mut engine = Engine::new();
        engine.call(json!({"do": "new_scene"}));
        let camera = json!({"Camera3d": {}, "Transform": {"translation": [x, 9, 9]}});
        let camera = engine.spawn(camera);
        let cells = engine.spawn(json!({"Cells": {"size": 64, "reach": 60}}));
        let ground = json!({"Shape": {"Cuboid": {"size": [40, 1, 40]}}, "Solid": {}, "RigidBody": "Static", "Transform": {"translation": [x, 0, 0]}});
        put(&mut engine, cells, ground);
        let boxes: Vec<Id> = (0..6)
            .map(|index| {
                let height = 1.3 + index as f32 * 1.2;
                let components = json!({"Shape": {"Cuboid": {"size": [1, 1, 1]}}, "Solid": {}, "RigidBody": "Dynamic",
                    "Transform": {"translation": [x + index as f32 * 0.25, height, 0.5]}});
                put(&mut engine, cells, components)
            })
            .collect();
        let scene = engine.get(camera);
        engine.enter(Mode::Paused);
        engine.call(json!({"do": "step", "ticks": 200}));
        let ends: Vec<Value> = (boxes.iter())
            .map(|id| engine.get(*id).components["Transform"].clone())
            .collect();
        let hit = cast(&mut engine, [x + 5.0, 9.0, 5.0]).expect("the ground");
        assert_eq!((hit.point, hit.distance), ([x + 5.0, 0.5, 5.0], 8.5));
        engine.call(json!({"do": "stop"}));
        assert_eq!(engine.get(camera), scene);
        ends
    };
    assert_eq!(run(0.0), run(KM100));
}

#[test]
fn nothing_jumps_when_the_origin_moves() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut engine = Engine::with(move |app| {
        app.insert_resource(Project(path));
    });
    engine.call(json!({"do": "new_scene"}));
    fs::create_dir(dir.path().join("scripts")).unwrap();
    // Says where it is and what is under it, as a script sees it.
    let script = r#"import { cast, get, place, readTransforms, set, type Id } from "locus";
export function tick(mine: Id[]): void {
  for (const id of mine) {
    const at = get(id, "Transform")!.translation;
    const seen = [place(id)[0], readTransforms([id])[0], cast([at[0], 5, 0], [0, -1, 0], { ignore: [id] })!.point[0]];
    if (seen.some((x) => Math.abs(x - at[0]) > 0.001)) throw new Error("not in the world: " + [at[0], ...seen]);
    set(id, "Steer", { go: [0, 1], heading: -90 });
  }
}
"#;
    fs::write(dir.path().join("scripts/walk.ts"), script).unwrap();
    engine.spawn(json!({"Shape": {"Cuboid": {"size": [400, 1, 10]}}, "Solid": {}, "RigidBody": "Static", "Transform": {"translation": [2100, -0.5, 0]}}));
    let walker = engine.spawn(json!({"Character": {"speed": 6}, "Shape": {"Capsule": {"radius": 0.4, "length": 1}}, "Solid": {},
        "Script": {"file": "scripts/walk.ts"}, "Transform": {"translation": [2040, 0.95, 0]}}));
    engine.spawn(json!({"Camera3d": {}, "Follow": {"target": walker}}));
    let small =
        engine.spawn(json!({"Name": "Small", "Transform": {"translation": [0.123456, 0, -0.1]}}));
    let was = engine.get(small);
    engine.enter(Mode::Paused);
    engine.call(json!({"do": "step", "ticks": 60}));
    let mut last = at(&mut engine, walker);
    for _ in 0..300 {
        engine.call(json!({"do": "step", "ticks": 1}));
        let now = at(&mut engine, walker);
        let went = now.x - last.x;
        assert!((went - 0.1).abs() < 0.002, "{last} to {now}");
        assert!((now.y - last.y).abs() < 0.001, "{last} to {now}");
        let stance = engine.get(walker).components["Stance"].clone();
        let under = stance["ground"]["point"][0].as_f64().expect("it stands") as f32;
        assert!((under - now.x).abs() < 0.2, "{stance} at {now}");
        last = now;
    }
    assert!(last.x > 2070.0);
    assert_eq!(engine.get(small), was, "not a digit lost");
    let Reply::Scripts(scripts) = engine.call(json!({"do": "scripts"})) else {
        panic!("scripts");
    };
    assert_eq!(scripts[0].error, None);
    engine.call(json!({"do": "stop"}));
    assert_eq!(engine.get(small), was);
}

#[test]
fn edits_far_away_are_where_they_were_put() {
    let mut engine = Engine::new();
    engine.call(json!({"do": "new_scene"}));
    let small =
        engine.spawn(json!({"Name": "Small", "Transform": {"translation": [0.123456, 0, -0.1]}}));
    let was = engine.get(small);
    let far = engine.spawn(json!({"Shape": {"Cuboid": {"size": [1, 1, 1]}}, "Transform": {"translation": [KM100 + 0.5, 0, -KM100]}}));
    let before = engine.get(far);
    let hit = cast(&mut engine, [KM100 + 0.5, 5.0, -KM100]).expect("the cube");
    assert_eq!((hit.id, hit.point), (far, [KM100 + 0.5, 0.5, -KM100]));
    let all = |engine: &mut Engine| (engine.get(small), engine.get(far));
    assert_eq!(all(&mut engine), (was.clone(), before.clone()));
    // By a step that 32 bits can't hold at once there.
    engine.call(
        json!({"do": "set", "id": far, "component": "Transform", "path": "scale.y", "value": 3}),
    );
    engine.call(
        json!({"do": "set", "id": small, "component": "Transform", "path": "scale.y", "value": 2}),
    );
    assert_eq!(at(&mut engine, small), vec3(0.123456, 0.0, -0.1));
    let hit = cast(&mut engine, [KM100 + 0.5, 5.0, -KM100]).expect("the cube");
    assert_eq!(hit.point[1], 1.5);
    engine.call(json!({"do": "undo"}));
    engine.call(json!({"do": "undo"}));
    assert_eq!(all(&mut engine), (was, before));
    let hit = cast(&mut engine, [0.2, 5.0, 0.0]);
    assert_eq!(hit, None, "the origin is back and so is the cube");
}
