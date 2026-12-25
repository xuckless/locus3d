//! Every command, in every mode, right and wrong.

mod common;
#[path = "common/model.rs"]
mod model;

use std::collections::BTreeSet;

use bevy::gizmos::transform_gizmo::{TransformGizmoCamera, TransformGizmoState};
use bevy::input::ButtonState;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use common::{Engine, command};
use locus_engine::Screen;
use locus_engine::edit::Gesture;
use locus_engine::script::Project;
use locus_protocol::{Command, CommandError, Id, Mode, Reply, Tool};
use model::{glb, put};
use schemars::schema_for;
use serde_json::{Value, json};

const MODES: [Mode; 3] = [Mode::Edit, Mode::Playing, Mode::Paused];

/// A parent (0) with a child (1), and a box (2) that falls onto a floor (3), under a light (4), before a camera (5).
fn furnish(engine: &mut Engine) {
    let parts = [
        json!({"Name": "Parent", "Persona": {}}),
        json!({"Name": "Child", "Shape": {"Sphere": {"radius": 0.5}}, "Transform": {"translation": [3, 0.5, 0]}}),
        json!({"Name": "Box", "Shape": {"Cuboid": {"size": [1, 1, 1]}}, "Surface": {"roughness": 0.25},
            "RigidBody": "Dynamic", "Solid": "AsSeen", "Transform": {"translation": [0, 3, 0]}}),
        json!({"Name": "Floor", "Shape": {"Plane": {"size": [20, 20]}}, "RigidBody": "Static", "Solid": "AsSeen"}),
        json!({"DirectionalLight": {"illuminance": 5000}}),
        json!({"Name": "Camera", "Camera3d": {}, "Transform": {"translation": [0, 2, 10]}}),
    ];
    for (index, part) in parts.into_iter().enumerate() {
        assert_eq!(engine.spawn(part), Id(index as u64));
    }
    engine.call(json!({"do": "reparent", "id": 1, "parent": 0}));
}

fn furnished() -> Engine {
    let mut engine = Engine::new();
    furnish(&mut engine);
    engine
}

fn place(engine: &mut Engine, id: u64) -> [f64; 3] {
    let place = engine.get(Id(id)).components["Transform"]["translation"].clone();
    serde_json::from_value(place).unwrap()
}

/// Whether each command works in Edit, Playing and Paused. The rows name every command there is.
#[test]
fn every_command_in_every_mode() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("scene.bsn");
    const ALWAYS: [bool; 3] = [true; 3];
    const EDIT: [bool; 3] = [true, false, false];
    let rows = [
        (json!({"do": "status"}), ALWAYS),
        (json!({"do": "types"}), ALWAYS),
        (json!({"do": "scripts"}), ALWAYS),
        (json!({"do": "connections"}), ALWAYS),
        (json!({"do": "animations", "id": 0}), ALWAYS),
        (json!({"do": "pose", "id": 0}), EDIT),
        (json!({"do": "seek", "id": 0, "seconds": 1}), EDIT),
        (
            json!({"do": "key", "id": 0, "entity": 0, "seconds": 1}),
            EDIT,
        ),
        (
            json!({"do": "live", "model": "none.glb", "nodes": {}}),
            ALWAYS,
        ),
        (json!({"do": "graphs"}), ALWAYS),
        (json!({"do": "behaviours"}), ALWAYS),
        (json!({"do": "cells"}), ALWAYS),
        (json!({"do": "materials"}), ALWAYS),
        (json!({"do": "effects"}), ALWAYS),
        (
            json!({"do": "burst", "file": "a.effect.json", "at": [0, 0, 0]}),
            [false, true, true],
        ),
        (json!({"do": "sounds"}), ALWAYS),
        (
            json!({"do": "play_sound", "file": "a.wav"}),
            [false, true, true],
        ),
        (
            json!({"do": "set_volume", "bus": "Music", "volume": 0.5}),
            [false, true, true],
        ),
        (json!({"do": "record_sound"}), ALWAYS),
        (
            json!({"do": "query", "with": ["Shape"], "fetch": ["Shape"]}),
            ALWAYS,
        ),
        (json!({"do": "get", "id": 0}), ALWAYS),
        (json!({"do": "spawn"}), ALWAYS),
        (json!({"do": "despawn", "id": 0}), ALWAYS),
        (
            json!({"do": "insert", "id": 0, "components": {"Shape": {}}}),
            ALWAYS,
        ),
        (
            json!({"do": "remove", "id": 2, "components": ["Surface"]}),
            ALWAYS,
        ),
        (
            json!({"do": "set", "id": 0, "component": "Transform", "path": "translation.x", "value": 1}),
            ALWAYS,
        ),
        (json!({"do": "animate", "id": 0, "parameters": {}}), ALWAYS),
        (json!({"do": "reparent", "id": 1}), ALWAYS),
        // The entity is the scene's own, which has no file to go back to.
        (json!({"do": "revert", "id": 0}), ALWAYS),
        (json!({"do": "batch", "edits": [{"do": "spawn"}]}), ALWAYS),
        (
            json!({"do": "sculpt", "id": 0, "brush": "raise", "along": [[0, 0, 0]], "radius": 5, "strength": 1}),
            EDIT,
        ),
        (json!({"do": "split_terrain", "id": 0, "across": 2}), EDIT),
        (
            json!({"do": "set_material", "file": "a.material.json", "value": {}}),
            EDIT,
        ),
        (json!({"do": "reach", "id": 0, "to": [0, 0, 0]}), EDIT),
        (json!({"do": "use_pose", "id": 0, "from": "rest"}), EDIT),
        (
            json!({"do": "save_pose", "id": 0, "file": "a.pose.json"}),
            EDIT,
        ),
        (json!({"do": "use_steps", "steps": {"metres": 0.5}}), ALWAYS),
        (json!({"do": "use_camera"}), EDIT),
        (json!({"do": "frame", "id": 5, "on": [2]}), EDIT),
        (json!({"do": "join", "id": 1, "to": 2}), EDIT),
        (json!({"do": "put_down", "ids": [2]}), EDIT),
        (
            json!({"do": "pack", "ids": [2], "file": "scenes/box.bsn"}),
            EDIT,
        ),
        (json!({"do": "undo"}), EDIT),
        (json!({"do": "redo"}), EDIT),
        (json!({"do": "play"}), ALWAYS),
        (json!({"do": "pause"}), ALWAYS),
        (json!({"do": "step", "ticks": 1}), [false, false, true]),
        (
            json!({"do": "film", "id": 0, "path": dir.path().join("film"), "ticks": 1, "views": []}),
            [false, false, true],
        ),
        (json!({"do": "hold", "keys": ["KeyW"]}), ALWAYS),
        (json!({"do": "actions"}), ALWAYS),
        (
            json!({"do": "use_context", "name": "all", "active": false}),
            [false, true, true],
        ),
        (json!({"do": "interface"}), ALWAYS),
        // It has no Button.
        (json!({"do": "press", "id": 0}), [false, true, true]),
        (json!({"do": "use_language"}), ALWAYS),
        (json!({"do": "rebind", "action": "jump"}), ALWAYS),
        (
            json!({"do": "emit", "id": 0, "signal": "rang"}),
            [false, true, true],
        ),
        (json!({"do": "save_game", "name": "a"}), [false, true, true]),
        // There is none of that name.
        (json!({"do": "load_game", "name": "none"}), ALWAYS),
        (json!({"do": "delete_game", "name": "none"}), ALWAYS),
        (json!({"do": "saved_games"}), ALWAYS),
        // The scene has changes that are not saved.
        (
            json!({"do": "record", "path": dir.path().join("a.jsonl")}),
            EDIT,
        ),
        (
            json!({"do": "replay", "path": dir.path().join("a.jsonl")}),
            EDIT,
        ),
        (json!({"do": "questions"}), ALWAYS),
        (json!({"do": "use_answers", "from": "model"}), EDIT),
        // There is nothing here that makes models, and none was asked for.
        (
            json!({"do": "make_model", "file": "a.glb", "text": "A crate"}),
            EDIT,
        ),
        (json!({"do": "models_made"}), ALWAYS),
        (json!({"do": "stop_making", "file": "a.glb"}), ALWAYS),
        (
            json!({"do": "ask", "id": 0, "question": {"text": "Who is there?"}}),
            [false, true, true],
        ),
        (json!({"do": "stop"}), ALWAYS),
        (json!({"do": "new_scene"}), EDIT),
        (json!({"do": "open", "path": file}), EDIT),
        (
            json!({"do": "save", "path": dir.path().join("other.bsn")}),
            ALWAYS,
        ),
        (json!({"do": "select", "ids": [0]}), ALWAYS),
        // Without an editor or a window there is no view to turn.
        (json!({"do": "focus", "ids": [0]}), ALWAYS),
        (json!({"do": "use_tool", "tool": "move"}), ALWAYS),
        (
            json!({"do": "use_brush", "brush": "smooth", "radius": 4, "strength": 0.5}),
            ALWAYS,
        ),
        (json!({"do": "pick", "x": 1, "y": 1}), ALWAYS),
        (json!({"do": "look"}), ALWAYS),
        (
            json!({"do": "cast", "from": [0, 9, 0], "direction": [0, -1, 0]}),
            ALWAYS,
        ),
        (json!({"do": "navmeshes"}), ALWAYS),
        // There is no navmesh.
        (
            json!({"do": "path", "from": [0, 0, 0], "to": [1, 0, 0]}),
            ALWAYS,
        ),
        // It needs a GPU, which this engine has none of; that is its answer in every mode.
        (
            json!({"do": "screenshot", "path": dir.path().join("a.png")}),
            ALWAYS,
        ),
        (json!({"do": "preview", "file": "scenes/none.bsn"}), ALWAYS),
        (json!({"do": "quit"}), ALWAYS),
    ];
    // These are refused for reasons of their own where they are possible.
    const REFUSED: [&str; 14] = [
        "make_model",
        "stop_making",
        "press",
        "screenshot",
        "focus",
        "revert",
        "preview",
        "path",
        "reach",
        "join",
        "load_game",
        "delete_game",
        "record",
        "replay",
    ];
    let schema = schema_for!(Command).to_value();
    let all: BTreeSet<&str> = (schema["oneOf"].as_array().unwrap().iter())
        .map(|of| of["properties"]["do"]["const"].as_str().unwrap())
        .collect();
    let covered: BTreeSet<&str> = rows
        .iter()
        .map(|(row, _)| row["do"].as_str().unwrap())
        .collect();
    assert_eq!(covered, all);

    let mut engine = furnished();
    let input =
        json!({"contexts": [{"name": "all", "actions": [{"name": "jump", "kind": "button"}]}]});
    std::fs::write(dir.path().join("input.json"), input.to_string()).unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    let effect = json!({"parts": [{"burst": 1}]}).to_string();
    std::fs::write(dir.path().join("assets/a.effect.json"), effect).unwrap();
    // Two samples of silence.
    let sound = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0";
    std::fs::write(dir.path().join("assets/a.wav"), sound).unwrap();
    engine.0.insert_resource(Project(dir.path().into()));
    // `animations` is asked of it.
    engine
        .call(json!({"do": "insert", "id": 0, "components": {"Model": "", "AnimationGraph": {}, "Terrain": {}, "Timeline": {}}}));
    engine.call(json!({"do": "save", "path": file}));
    for (row, works) in rows {
        for (mode, works) in MODES.into_iter().zip(works) {
            // The same start for each: an edit done, and one undone.
            engine.call(json!({"do": "stop"}));
            engine.call(json!({"do": "open", "path": file}));
            for _ in 0..2 {
                engine.call(
                    json!({"do": "set", "id": 0, "component": "Name", "path": "", "value": "One"}),
                );
                engine.call(
                    json!({"do": "set", "id": 0, "component": "Name", "path": "", "value": "Two"}),
                );
            }
            engine.call(json!({"do": "undo"}));
            engine.enter(mode);
            let answer = engine.ask(command(row.clone()));
            let refused = REFUSED.contains(&row["do"].as_str().unwrap());
            match (refused, works) {
                (true, true) => assert!(
                    matches!(
                        answer,
                        Err(CommandError::NoView(_)
                            | CommandError::NoComponent(_)
                            | CommandError::BadValue(_)
                            | CommandError::File(_))
                    ),
                    "{row} in {mode:?}: {answer:?}"
                ),
                (false, true) => assert!(answer.is_ok(), "{row} in {mode:?}: {answer:?}"),
                (_, false) => assert_eq!(answer, Err(CommandError::WrongMode(mode)), "{row}"),
            }
        }
    }
}

#[test]
fn every_edit_is_undone_and_redone_exactly() {
    let rows = [
        json!({"do": "spawn"}),
        json!({"do": "spawn", "components": {"Name": "New", "Camera3d": {}}, "parent": 1}),
        json!({"do": "despawn", "id": 0}),
        json!({"do": "despawn", "id": 2}),
        json!({"do": "insert", "id": 0, "components": {"PointLight": {"intensity": 10}, "Name": "Lamp"}}),
        json!({"do": "insert", "id": 0, "components": {"Camera3d": {}}}),
        json!({"do": "remove", "id": 2, "components": ["RigidBody", "Transform"]}),
        json!({"do": "remove", "id": 5, "components": ["Lens"]}),
        json!({"do": "set", "id": 2, "component": "Transform", "path": "translation.y", "value": 0.1}),
        json!({"do": "set", "id": 2, "component": "Shape", "path": "", "value": {"Capsule": {"radius": 0.3, "length": 1.1}}}),
        json!({"do": "set", "id": 2, "component": "Surface", "path": "base_color", "value": {"Srgba": {"red": 1, "green": 0, "blue": 0, "alpha": 1}}}),
        json!({"do": "reparent", "id": 1}),
        json!({"do": "reparent", "id": 2, "parent": 1}),
        json!({"do": "batch", "edits": [
            {"do": "insert", "id": 0, "components": {"Camera3d": {}}},
            // What comes along with an earlier edit's component is there for the later one.
            {"do": "set", "id": 0, "component": "Lens", "path": "fov", "value": 70},
            {"do": "reparent", "id": 2, "parent": 0},
            {"do": "despawn", "id": 1},
        ]}),
    ];
    for row in rows {
        let mut engine = furnished();
        let before = engine.scene();
        engine.call(row.clone());
        let after = engine.scene();
        assert_ne!(before, after, "{row}");
        for _ in 0..2 {
            engine.call(json!({"do": "undo"}));
            assert_eq!(engine.scene(), before, "undo {row}");
            engine.call(json!({"do": "redo"}));
            assert_eq!(engine.scene(), after, "redo {row}");
        }
        assert_eq!(
            engine.refused(json!({"do": "redo"})),
            CommandError::NoHistory
        );
    }
}

/// What is done in a gesture test: to the name of an entity, or between.
enum Do {
    Name(Option<(u64, u64)>, &'static str),
    Other(&'static str),
    Refused(&'static str),
}

#[test]
fn a_gesture_is_one_step_until_something_comes_between() {
    use Do::*;
    let one = Some((1, 7));
    // What each undo brings back, from the last on.
    let rows: Vec<(&str, Vec<Do>, &[&str])> = vec![
        (
            "one gesture",
            vec![Name(one, "1"), Name(one, "2"), Name(one, "3")],
            &["0"],
        ),
        (
            "no gesture",
            vec![Name(None, "1"), Name(None, "2")],
            &["1", "0"],
        ),
        (
            "another number",
            vec![Name(one, "1"), Name(Some((1, 8)), "2"), Name(one, "3")],
            &["2", "1", "0"],
        ),
        (
            "another client",
            vec![Name(one, "1"), Name(Some((2, 7)), "2"), Name(one, "3")],
            &["2", "1", "0"],
        ),
        (
            "a lone edit",
            vec![Name(one, "1"), Name(None, "2"), Name(one, "3")],
            &["2", "1", "0"],
        ),
        (
            "another number that changes nothing",
            vec![Name(one, "1"), Name(Some((1, 8)), "1"), Name(one, "2")],
            &["1", "0"],
        ),
        (
            "undo",
            vec![Name(one, "1"), Other("undo"), Name(one, "2")],
            &["0"],
        ),
        (
            "undo of a later step",
            vec![
                Name(one, "1"),
                Name(None, "2"),
                Other("undo"),
                Name(one, "3"),
            ],
            &["1", "0"],
        ),
        (
            "undo and redo",
            vec![Name(one, "1"), Other("undo"), Other("redo"), Name(one, "2")],
            &["1", "0"],
        ),
        (
            "save",
            vec![Name(one, "1"), Other("save"), Name(one, "2")],
            &["1", "0"],
        ),
        (
            "back to the start",
            vec![Name(one, "1"), Name(one, "0")],
            &[],
        ),
        (
            "back and on",
            vec![Name(one, "1"), Name(one, "0"), Name(one, "2")],
            &["0"],
        ),
        (
            "a refused edit",
            vec![Name(one, "1"), Refused("spawn"), Name(one, "2")],
            &["0"],
        ),
        (
            "a look",
            vec![Name(one, "1"), Other("status"), Name(one, "2")],
            &["0"],
        ),
        (
            "edits while playing",
            vec![
                Other("play"),
                Name(one, "1"),
                Name(one, "2"),
                Other("stop"),
                Name(one, "3"),
            ],
            &["0"],
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.bsn");
    let mut engine = Engine::new();
    for (what, steps, expected) in rows {
        engine.call(json!({"do": "new_scene"}));
        let id = engine.spawn(json!({"Name": "0"}));
        engine.call(json!({"do": "save", "path": path}));
        engine.call(json!({"do": "open", "path": path}));
        let mut last = "0";
        for step in steps {
            match step {
                Name(gesture, name) => {
                    let gesture = gesture.map(|(client, number)| Gesture { client, number });
                    let set = json!({"do": "set", "id": id, "component": "Name", "path": "", "value": name});
                    engine
                        .ask_in(gesture, vec![command(set)])
                        .remove(0)
                        .unwrap();
                    last = name;
                }
                Other(command) => drop(engine.call(json!({"do": command}))),
                Refused(command) => drop(engine.refused(json!({"do": command, "parent": 99}))),
            }
        }
        let name = |engine: &mut Engine| engine.get(id).name.unwrap();
        let mut undone = Vec::new();
        while engine.status().can_undo {
            engine.call(json!({"do": "undo"}));
            undone.push(name(&mut engine));
        }
        assert_eq!(undone, expected, "{what}");
        while engine.status().can_redo {
            engine.call(json!({"do": "redo"}));
        }
        assert_eq!(name(&mut engine), last, "{what}, redone");
    }
}

/// The step holds what each entity was before the first edit that touched it, and is after the last.
#[test]
fn a_gesture_over_several_entities_is_undone_and_redone_whole() {
    let mut engine = furnished();
    let before = engine.scene();
    let edits = [
        json!({"do": "set", "id": 2, "component": "Transform", "path": "translation.x", "value": 1}),
        json!({"do": "spawn", "parent": 2}),
        json!({"do": "reparent", "id": 6, "parent": 3}),
        json!({"do": "spawn", "components": {"Name": "Made and unmade"}}),
        json!({"do": "despawn", "id": 7}),
        json!({"do": "despawn", "id": 2}),
    ];
    for edit in edits {
        let gesture = Some(Gesture {
            client: 0,
            number: 0,
        });
        engine
            .ask_in(gesture, vec![command(edit)])
            .remove(0)
            .unwrap();
    }
    let after = engine.scene();
    engine.call(json!({"do": "undo"}));
    assert_eq!(engine.scene(), before);
    engine.call(json!({"do": "redo"}));
    assert_eq!(engine.scene(), after);
}

#[test]
fn a_failed_command_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let broken = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        json!({"do": "open", "path": path})
    };
    let no_entity = |error: &CommandError| *error == CommandError::NoEntity(Id(99));
    let bad_value = |error: &CommandError| matches!(error, CommandError::BadValue(text) if text.contains("expected"));
    let file = |error: &CommandError| matches!(error, CommandError::File(_));
    type Expected<'a> = &'a dyn Fn(&CommandError) -> bool;
    let insert = |components: Value| json!({"do": "insert", "id": 0, "components": components});
    let set = |component: &str, path: &str, value: Value| json!({"do": "set", "id": 2, "component": component, "path": path, "value": value});
    let rows: Vec<(Value, Expected)> = vec![
        (json!({"do": "get", "id": 99}), &no_entity),
        (json!({"do": "despawn", "id": 99}), &no_entity),
        (json!({"do": "spawn", "parent": 99}), &no_entity),
        (json!({"do": "reparent", "id": 1, "parent": 99}), &no_entity),
        (json!({"do": "select", "ids": [0, 99]}), &no_entity),
        (json!({"do": "focus", "ids": [0, 99]}), &no_entity),
        (json!({"do": "focus", "ids": []}), &|error| {
            matches!(error, CommandError::BadValue(_))
        }),
        (
            insert(json!({"Name": "Kept out", "Transfrom": {}})),
            &|error| matches!(error, CommandError::NoType { name, close } if name == "Transfrom" && close[0] == "Transform"),
        ),
        // Derived, so not for editing.
        (insert(json!({"Mesh3d": {}})), &|error| {
            matches!(error, CommandError::NoType { .. })
        }),
        (json!({"do": "query", "with": ["Shap"]}), &|error| {
            matches!(error, CommandError::NoType { .. })
        }),
        (
            insert(json!({"Transform": {"translation": [1, 2]}})),
            &bad_value,
        ),
        (
            insert(json!({"Transform": {"position": [1, 2, 3]}})),
            &bad_value,
        ),
        (
            insert(json!({"Transform": {"rotation": [0, 0, 0, 0]}})),
            &bad_value,
        ),
        (
            insert(json!({"Transform": {"translation": [1e39, 0, 0]}})),
            &bad_value,
        ),
        (
            insert(json!({"Shape": {"Sphere": {"radius": -1}}})),
            &bad_value,
        ),
        (insert(json!({"Shape": "Blob"})), &bad_value),
        (insert(json!({"Lens": {"near": 10, "far": 1}})), &bad_value),
        (
            insert(json!({"Environment": {"brightness": -1}})),
            &bad_value,
        ),
        (
            insert(json!({"Environment": {"sky": {"Picture": "../sky.exr"}}})),
            &bad_value,
        ),
        (insert(json!({"Environment": {"bloom": 2}})), &bad_value),
        (set("Transform", "translation.x", json!("far")), &bad_value),
        (set("Transform", "translation.w", json!(1)), &bad_value),
        (set("Shape", "Cuboid", json!(1)), &bad_value),
        (set("PointLight", "intensity", json!(1)), &|error| {
            *error == CommandError::NoComponent("PointLight".into())
        }),
        (
            json!({"do": "remove", "id": 2, "components": ["Shape", "SpotLight"]}),
            &|error| *error == CommandError::NoComponent("SpotLight".into()),
        ),
        (json!({"do": "reparent", "id": 0, "parent": 1}), &|error| {
            *error == CommandError::ParentLoop
        }),
        (json!({"do": "reparent", "id": 0, "parent": 0}), &|error| {
            *error == CommandError::ParentLoop
        }),
        (
            json!({"do": "batch", "edits": [{"do": "spawn"}, {"do": "despawn", "id": 0}, {"do": "get", "id": 1}]}),
            &|error| {
                *error
                    == CommandError::InBatch {
                        index: 2,
                        error: Box::new(CommandError::NotAnEdit("get".into())),
                    }
            },
        ),
        // Gone by the edit before it.
        (
            json!({"do": "batch", "edits": [{"do": "despawn", "id": 0}, {"do": "despawn", "id": 1}]}),
            &|error| {
                *error
                    == CommandError::InBatch {
                        index: 1,
                        error: Box::new(CommandError::NoEntity(Id(1))),
                    }
            },
        ),
        (
            json!({"do": "batch", "edits": [{"do": "batch", "edits": []}]}),
            &|error| {
                *error
                    == CommandError::InBatch {
                        index: 0,
                        error: Box::new(CommandError::NotAnEdit("batch".into())),
                    }
            },
        ),
        (json!({"do": "redo"}), &|error| {
            *error == CommandError::NoHistory
        }),
        (json!({"do": "save"}), &|error| {
            *error == CommandError::NoPath
        }),
        (
            json!({"do": "save", "path": dir.path().join("no/such/place.bsn")}),
            &file,
        ),
        (
            json!({"do": "open", "path": dir.path().join("missing.bsn")}),
            &file,
        ),
        (broken("syntax.bsn", "#Half locus::Shape::Sphere {"), &file),
        (broken("type.bsn", "#A some::Unknown"), &file),
        (broken("field.bsn", "locus::Lens { fow: 3.0 }"), &file),
        (
            broken("value.bsn", "locus::Shape::Sphere { radius: -1.0 }"),
            &file,
        ),
        (
            broken(
                "twice.bsn",
                "bevy_ecs::hierarchy::Children [ locus::Id(1) -- locus::Id(1) ]",
            ),
            &file,
        ),
        (
            json!({"do": "hold", "keys": ["KeyW", "Spacebar"]}),
            &|error| matches!(error, CommandError::BadValue(text) if text.contains("Space")),
        ),
        (
            json!({"do": "cast", "from": [0, 0, 0], "direction": [0, 0, 0]}),
            &|error| matches!(error, CommandError::BadValue(_)),
        ),
        (
            json!({"do": "look", "from": {"eye": [1, 1, 1], "at": [1, 1, 1]}}),
            &|error| matches!(error, CommandError::BadValue(_)),
        ),
    ];
    let mut engine = furnished();
    let (scene, status) = (engine.scene(), engine.status());
    for (row, expected) in rows {
        let error = engine.refused(row.clone());
        assert!(expected(&error), "{row}: {error}");
        assert_eq!(engine.scene(), scene, "{row}");
        assert_eq!(engine.status(), status, "{row}");
    }
    // Ids too: the refused spawns took none.
    assert_eq!(engine.spawn(json!({})), Id(6));
}

#[test]
fn stop_brings_back_the_scene_as_it_was() {
    let mut engine = furnished();
    engine.call(json!({"do": "select", "ids": [2]}));
    let scene = engine.scene();
    let before = engine.status();
    engine.call(json!({"do": "pause"}));
    assert_eq!(
        engine.scene(),
        scene,
        "nothing has moved before the first tick"
    );
    engine.call(json!({"do": "step", "ticks": 30}));
    assert!(place(&mut engine, 2)[1] < 2.0, "the box falls");
    engine.call(json!({"do": "despawn", "id": 0}));
    engine.call(json!({"do": "set", "id": 3, "component": "Transform", "path": "translation.y", "value": -5}));
    let made = engine.spawn(json!({"Name": "Made while playing"}));
    let playing = engine.status();
    assert_eq!((playing.tick, playing.can_undo), (30, false));
    engine.call(json!({"do": "play"}));
    engine.call(json!({"do": "stop"}));

    assert_eq!(engine.scene(), scene);
    let after = engine.status();
    assert_eq!((after.mode, after.tick), (Mode::Edit, 0));
    assert!(after.revision > before.revision);
    assert_eq!(
        (
            after.can_undo,
            after.can_redo,
            after.unsaved,
            &after.selected
        ),
        (
            before.can_undo,
            before.can_redo,
            before.unsaved,
            &before.selected
        )
    );
    // The history is that of the scene, not of the game.
    engine.call(json!({"do": "undo"}));
    assert_eq!(engine.get(Id(1)).parent, None);
    let next = engine.spawn(json!({}));
    assert!(
        scene.iter().all(|entity| entity.id < next) && next < made,
        "a scene and its games never have an id in common"
    );
}

#[test]
fn a_saved_scene_opens_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.bsn");
    let mut engine = furnished();
    // One of every type, and names that need care.
    let Reply::Types(types) = engine.call(json!({"do": "types"})) else {
        panic!()
    };
    // But for a Cell, which only the engine makes.
    for of in types.iter().filter(|of| of.name != "Cell") {
        engine.spawn(json!({ of.name.clone(): of.default }));
    }
    for name in ["", "two words", "\"quoted\" \\ and\nbroken", "ünï", "true"] {
        engine.spawn(json!({"Name": name, "Transform": {"translation": [0.1, 1e-7, -123456.79]}}));
    }
    engine.call(json!({"do": "remove", "id": 1, "components": ["Transform", "Visibility"]}));
    let scene = engine.scene();
    assert!(engine.status().unsaved);
    engine.call(json!({"do": "save", "path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        (engine.status().unsaved, engine.status().scene),
        (false, Some(path.clone()))
    );

    engine.call(json!({"do": "undo"}));
    assert!(engine.status().unsaved);
    engine.call(json!({"do": "redo"}));
    assert!(!engine.status().unsaved, "back at what was saved");

    engine.call(json!({"do": "new_scene"}));
    assert_eq!(engine.scene(), []);
    engine.call(json!({"do": "open", "path": path}));
    assert_eq!(engine.scene(), scene);
    let status = engine.status();
    assert_eq!((status.unsaved, status.can_undo), (false, false));

    // Saved while the game runs, it is the scene and not the game.
    engine.call(json!({"do": "pause"}));
    engine.call(json!({"do": "step", "ticks": 10}));
    engine.call(json!({"do": "save"}));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(files.len(), 1, "nothing is left beside the file");
}

#[test]
fn a_scene_written_by_hand_gets_ids_and_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hand.bsn");
    let text = "#Root locus::Shape::Sphere { radius: 2.0 }
        bevy_ecs::hierarchy::Children [
            #\"In it\" locus::Lens
            --
            bevy_camera::visibility::Visibility::Hidden
            bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 1.0, y: 0.0, z: 0.0 } }
        ]";
    std::fs::write(&path, text).unwrap();
    let mut engine = Engine::new();
    engine.call(json!({"do": "open", "path": path}));
    let scene = engine.scene();
    let parents: Vec<_> = scene
        .iter()
        .map(|entity| (entity.id, entity.parent))
        .collect();
    assert_eq!(
        parents,
        [(Id(0), None), (Id(1), Some(Id(0))), (Id(2), Some(Id(0)))]
    );
    assert_eq!(
        scene[0].components["Visibility"],
        json!("Inherited"),
        "a shape brings it along"
    );
    assert_eq!(scene[1].name.as_deref(), Some("In it"));
    assert_eq!(scene[1].components["Lens"]["fov"], json!(45.0));
    assert_eq!(scene[2].components["Visibility"], json!("Hidden"));
    assert_eq!(
        scene[2].components["Transform"]["scale"],
        json!([1.0, 1.0, 1.0])
    );

    // Ids of one's own change nothing about that.
    std::fs::write(&path, "locus::Id(7) locus::Shape::Sphere { radius: 2.0 }").unwrap();
    engine.call(json!({"do": "open", "path": path}));
    let scene = engine.scene();
    assert_eq!(scene[0].id, Id(7));
    assert_eq!(scene[0].components["Visibility"], json!("Inherited"));
}

/// JSON schema, as far as the engine's schemas use it. A crate for all of it would have Bevy built twice, for other features
/// of what they share.
fn fits(schema: &Value, value: &Value) -> bool {
    schema.as_object().unwrap().iter().all(|(rule, of)| {
        let list = || of.as_array().unwrap().iter();
        match rule.as_str() {
            "type" => match of.as_str().unwrap() {
                "null" => value.is_null(),
                "boolean" => value.is_boolean(),
                "integer" => value.is_i64() || value.is_u64(),
                "number" => value.is_number(),
                "string" => value.is_string(),
                "array" => value.is_array(),
                "object" => value.is_object(),
                other => panic!("the type {other}"),
            },
            "title" => of.is_string(),
            "const" => value == of,
            "oneOf" => list().filter(|schema| fits(schema, value)).count() == 1,
            "anyOf" => list().any(|schema| fits(schema, value)),
            "required" => list().all(|name| value.get(name.as_str().unwrap()).is_some()),
            "minItems" => value
                .as_array()
                .is_none_or(|items| items.len() as u64 >= of.as_u64().unwrap()),
            "maxItems" => value
                .as_array()
                .is_none_or(|items| items.len() as u64 <= of.as_u64().unwrap()),
            "prefixItems" => list()
                .zip(value.as_array().into_iter().flatten())
                .all(|(schema, item)| fits(schema, item)),
            "items" => value
                .as_array()
                .into_iter()
                .flatten()
                .all(|item| fits(of, item)),
            "properties" => (value.as_object().into_iter().flatten())
                .all(|(name, value)| of.get(name).is_none_or(|schema| fits(schema, value))),
            "additionalProperties" => {
                (value.as_object().into_iter().flatten()).all(|(name, value)| {
                    schema["properties"].get(name).is_some() || (of.is_object() && fits(of, value))
                })
            }
            other => panic!("the rule {other}"),
        }
    })
}

/// The schemas an agent reads must describe the values the engine gives.
#[test]
fn every_type_has_a_schema_that_its_default_fits() {
    let mut engine = Engine::new();
    let Reply::Types(types) = engine.call(json!({"do": "types"})) else {
        panic!()
    };
    let names: Vec<_> = types.iter().map(|of| of.name.as_str()).collect();
    let expected = [
        "Animation",
        "AnimationGraph",
        "AnimationState",
        "Bar",
        "Behaviour",
        "Button",
        "Camera3d",
        "Cell",
        "Cells",
        "Character",
        "Cloth",
        "Connections",
        "Dialogue",
        "DirectionalLight",
        "Effect",
        "Environment",
        "Feet",
        "Follow",
        "Footing",
        "Hair",
        "Instance",
        "Jiggle",
        "Joint",
        "Label",
        "Lens",
        "Mass",
        "Material",
        "Menu",
        "Model",
        "Name",
        "NavArea",
        "NavLink",
        "Navigator",
        "Navmesh",
        "Noticed",
        "Orbit",
        "Panel",
        "Passed",
        "Persona",
        "Pin",
        "PointLight",
        "Presence",
        "Ragdoll",
        "RigidBody",
        "Route",
        "Scatter",
        "Script",
        "Senses",
        "Shape",
        "Shots",
        "Showing",
        "Slider",
        "Socket",
        "Solid",
        "Sound",
        "SpotLight",
        "Stance",
        "Steer",
        "Surface",
        "Terrain",
        "Thoughts",
        "Timeline",
        "Transform",
        "Trigger",
        "Visibility",
    ];
    assert_eq!(names, expected);
    for of in &types {
        assert!(
            fits(&of.schema, &of.default),
            "{}: {} does not fit {}",
            of.name,
            of.default,
            of.schema
        );
    }
    let schema = |name: &str| &types.iter().find(|of| of.name == name).unwrap().schema;
    let titles = [
        ("Transform", "/properties/rotation/title", "Quat"),
        ("Transform", "/properties/translation/title", "Vec3"),
        ("Surface", "/properties/base_color/title", "Color"),
        ("Surface", "/properties/emissive/title", "LinearRgba"),
        (
            "Surface",
            "/properties/base_color/oneOf/0/properties/Srgba/title",
            "Srgba",
        ),
    ];
    for (name, place, title) in titles {
        assert_eq!(
            schema(name).pointer(place),
            Some(&json!(title)),
            "{name}{place}"
        );
    }
    let shape = schema("Shape");
    let rows = [
        (json!({"Sphere": {"radius": 1}}), true),
        (json!({"Cuboid": {"size": [1, 2, 3]}}), true),
        (json!({"Cuboid": {"size": [1, 2]}}), false),
        (json!({"Blob": {}}), false),
        (json!("Sphere"), false),
    ];
    for (value, expected) in rows {
        assert_eq!(fits(shape, &value), expected, "{value}");
    }
}

/// How a key and the pointer were seen by a game's code, tick by tick.
#[derive(Resource, Default)]
struct Diary(Vec<(bool, bool, bool, f32)>);

fn write_diary(
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    mut diary: ResMut<Diary>,
) {
    let key = KeyCode::KeyW;
    diary.0.push((
        keys.just_pressed(key),
        keys.pressed(key),
        keys.just_released(key),
        motion.delta.x,
    ));
}

/// What a person did in the frame of the Play was meant for the editor.
#[test]
fn a_game_starts_without_the_input_of_the_frame_it_starts_in() {
    let mut engine = Engine::with(|app| {
        app.init_resource::<Diary>()
            .add_systems(FixedUpdate, write_diary);
    });
    engine.key(KeyCode::KeyW, ButtonState::Pressed);
    engine.motion(3.0, 0.0);
    engine.call(json!({"do": "play"}));
    engine.0.update();
    engine.key(KeyCode::KeyW, ButtonState::Pressed);
    engine.0.update();
    let diary = &engine.0.world().resource::<Diary>().0;
    assert_eq!(diary[0], (false, false, false, 0.0));
    assert!(diary.contains(&(true, true, false, 0.0)), "{diary:?}");
}

/// A press is new for one tick, whether the ticks come one a frame, many a frame or in a Step.
#[test]
fn what_is_held_reaches_the_ticks_as_a_persons_input() {
    let hold = json!({"do": "hold", "keys": ["KeyW"], "pointer": [2, 0]});
    let let_go = json!({"do": "hold"});
    let expected = [
        (false, false, false, 0.0),
        (true, true, false, 2.0),
        (false, true, false, 2.0),
        (false, true, false, 2.0),
        (false, false, true, 0.0),
        (false, false, false, 0.0),
    ];
    let mut engine = Engine::with(|app| {
        app.init_resource::<Diary>()
            .add_systems(FixedUpdate, write_diary);
    });
    let diary =
        |engine: &mut Engine| std::mem::take(&mut engine.0.world_mut().resource_mut::<Diary>().0);
    engine.call(json!({"do": "pause"}));
    let steps = |ticks: u32| json!({"do": "step", "ticks": ticks});
    for row in [steps(1), hold.clone(), steps(3), let_go, steps(2)] {
        engine.call(row);
    }
    assert_eq!(diary(&mut engine), expected);

    // Held from before the start, and let go by the end of the game.
    engine.call(json!({"do": "stop"}));
    engine.call(hold);
    engine.call(json!({"do": "play"}));
    for _ in 0..5 {
        engine.0.update();
    }
    engine.call(json!({"do": "stop"}));
    let played = diary(&mut engine);
    assert!(played.len() >= 4 && played[0] == expected[1], "{played:?}");
    assert!(
        played[1..].iter().all(|tick| *tick == expected[2]),
        "{played:?}"
    );
    engine.call(json!({"do": "pause"}));
    engine.call(steps(2));
    assert_eq!(diary(&mut engine), [expected[0]; 2]);
}

/// A game in which input decides what the physics does.
fn push(keys: Res<ButtonInput<KeyCode>>, mut bodies: Query<(&Name, avian3d::prelude::Forces)>) {
    use avian3d::prelude::WriteRigidBodyForces;
    for (name, mut forces) in &mut bodies {
        if keys.pressed(KeyCode::KeyW) && name.as_str() == "Pushed" {
            forces.apply_force(Vec3::X * 40.0);
        }
        if keys.just_pressed(KeyCode::Space) {
            forces.apply_linear_impulse(Vec3::Y * 3.0);
        }
    }
}

#[test]
fn the_same_playtest_gives_the_same_state_every_time() {
    let furnish = |engine: &mut Engine| {
        engine.spawn(json!({"Shape": {"Plane": {"size": [50, 50]}}, "RigidBody": "Static", "Solid": "AsSeen"}));
        for index in 0..12 {
            let name = if index == 0 { "Pushed" } else { "Stacked" };
            let place = [
                0.9 * f64::from(index % 3),
                0.6 + 1.05 * f64::from(index / 3),
                0.07 * f64::from(index),
            ];
            engine.spawn(
                json!({"Name": name, "Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic",
                "Transform": {"translation": place}}),
            );
        }
    };
    // The steps differ in how they are cut up, never in what is held at a tick.
    let playtests: [&[u32]; 2] = [&[40, 40], &[1, 39, 7, 33]];
    let mut ends = Vec::new();
    let mut engines: Vec<Engine> = (0..2)
        .map(|_| {
            Engine::with(|app| {
                app.add_systems(FixedUpdate, push);
            })
        })
        .collect();
    for engine in &mut engines {
        furnish(engine);
        for playtest in playtests {
            engine.call(json!({"do": "pause"}));
            engine.call(json!({"do": "hold", "keys": ["KeyW"]}));
            let mut ticks = 0;
            for step in playtest {
                if ticks == 40 {
                    engine.call(json!({"do": "hold", "keys": ["KeyW", "Space"]}));
                }
                engine.call(json!({"do": "step", "ticks": step}));
                ticks += step;
            }
            assert_eq!(engine.status().tick, 80);
            ends.push(engine.scene());
            engine.call(json!({"do": "stop"}));
        }
    }
    assert!(ends.iter().all(|end| *end == ends[0]));
    assert_ne!(engines[0].scene(), ends[0], "something moved");
}

/// Asked in one go, so nothing but the engine's own order puts the questions after the edits.
#[test]
fn looking_sees_what_the_commands_before_it_did() {
    let mut engine = Engine::new();
    let answers = engine.ask_all(
        [
            json!({"do": "spawn", "components": {"Camera3d": {}, "Transform": {"translation": [0, 0, 10]}}}),
            json!({"do": "spawn", "components": {"Name": "Near", "Shape": {}}}),
            json!({"do": "spawn", "components": {"Name": "Far", "Shape": {}, "Transform": {"translation": [1.5, 0, -10]}}}),
            json!({"do": "spawn", "components": {"Name": "Behind", "Shape": {}, "Transform": {"translation": [0, 0, 20]}}}),
            json!({"do": "spawn", "components": {"Name": "Hidden", "Shape": {}, "Visibility": "Hidden"}}),
            json!({"do": "look"}),
            json!({"do": "pick", "x": 640, "y": 360}),
            json!({"do": "set", "id": 1, "component": "Transform", "path": "translation.x", "value": 100}),
            json!({"do": "pick", "x": 640, "y": 360}),
            json!({"do": "look", "from": {"eye": [100, 5, 0], "at": [100, 0, 0]}}),
            json!({"do": "cast", "from": [100, 5, 0], "direction": [0, -2, 0]}),
            json!({"do": "cast", "from": [100, 5, 0], "direction": [0, 1, 0]}),
            json!({"do": "set", "id": 0, "component": "Transform", "path": "translation.y", "value": 2}),
            json!({"do": "pick", "x": 640, "y": 660}),
            json!({"do": "pick", "x": 640, "y": 60}),
        ]
        .map(command)
        .into(),
    );
    let answers: Vec<Reply> = answers.into_iter().map(Result::unwrap).collect();
    let Reply::Seen(seen) = &answers[5] else {
        panic!()
    };
    let names: Vec<_> = seen
        .iter()
        .map(|seen| seen.name.as_deref().unwrap())
        .collect();
    assert_eq!(names, ["Near", "Far"]);
    assert!((seen[0].distance - 10.0).abs() < 1e-3, "{seen:?}");
    // A cube of a metre whose front is 9.5 m away, seen with 45 degrees over 720 pixels.
    let half = 0.5 / (9.5 * 22.5_f32.to_radians().tan()) * 360.0;
    let expected = [640.0 - half, 360.0 - half, 640.0 + half, 360.0 + half];
    assert!(
        seen[0]
            .rect
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.1),
        "{seen:?}"
    );
    let picked = |answer: &Reply| match answer {
        Reply::Picked(picked) => picked.clone(),
        other => panic!("{other:?}"),
    };
    let near = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).distance(b.into()) < 1e-2;
    let on_near = picked(&answers[6]).unwrap();
    assert_eq!(on_near.id, Some(Id(1)));
    assert!(near(on_near.point, [0.0, 0.0, 0.5]) && near(on_near.normal, [0.0, 0.0, 1.0]));
    // Straight ahead, along the ground.
    assert_eq!(picked(&answers[8]), None);
    let ground = picked(&answers[13]).unwrap();
    // 300 of the 360 pixels down from the middle, from 2 m up.
    let ahead = 2.0 / (300.0 / 360.0 * 22.5_f32.to_radians().tan());
    assert!(
        ground.id.is_none() && near(ground.normal, [0.0, 1.0, 0.0]),
        "{ground:?}"
    );
    assert!(near(ground.point, [0.0, 0.0, 10.0 - ahead]), "{ground:?}");
    assert_eq!(picked(&answers[14]), None, "the sky");
    let Reply::Seen(seen) = &answers[9] else {
        panic!()
    };
    assert_eq!(
        seen.iter().map(|seen| seen.id).collect::<Vec<_>>(),
        [Id(1)],
        "straight down"
    );
    let Reply::Hit(Some(hit)) = &answers[10] else {
        panic!("{answers:?}")
    };
    assert_eq!(hit.id, Id(1));
    assert!(
        (hit.distance - 4.5).abs() < 1e-3 && hit.normal[1] > 0.99,
        "{hit:?}"
    );
    assert_eq!(answers[11], Reply::Hit(None));
}

#[test]
fn a_pause_shows_the_last_tick_and_takes_edits() {
    let mut engine = furnished();
    engine.call(json!({"do": "play"}));
    while engine.status().tick < 5 {}
    engine.call(json!({"do": "pause"}));
    let tick = engine.status().tick;
    let held = engine.scene();
    for _ in 0..5 {
        engine.0.update();
    }
    assert_eq!((engine.scene(), engine.status().tick), (held, tick));
    // In one go with a step, which must start from the new place.
    let rows = [
        json!({"do": "set", "id": 2, "component": "Transform", "path": "translation", "value": [0, 50, 0]}),
        json!({"do": "step", "ticks": 1}),
    ];
    engine.ask_all(rows.map(command).into());
    let height = place(&mut engine, 2)[1];
    assert!((49.0..50.0).contains(&height), "{height}");
}

/// Bevy keeps messages until a tick has run, and while editing none do.
#[test]
fn messages_do_not_pile_up_while_editing() {
    let mut engine = Engine::new();
    for _ in 0..10 {
        engine
            .0
            .world_mut()
            .write_message(bevy::input::mouse::MouseMotion { delta: Vec2::X });
        engine.0.update();
    }
    let kept = engine
        .0
        .world()
        .resource::<Messages<bevy::input::mouse::MouseMotion>>()
        .len();
    assert!(kept <= 3, "{kept}");
}

impl Engine {
    /// Where a point of the world is seen, in pixels of the view.
    fn seen_at(&mut self, point: Vec3) -> Vec2 {
        let eye = self.eye();
        let seen = eye.rotation.inverse() * (point - eye.translation);
        let scale = 360.0 / 22.5_f32.to_radians().tan() / -seen.z;
        vec2(640.0 + seen.x * scale, 360.0 - seen.y * scale)
    }
}

/// The scheme in `pointer`, each row from the same start: 8 m before the origin and 3 m up, turned to it.
#[test]
fn drags_and_keys_move_the_view_and_nothing_else() {
    use MouseButton::{Left, Middle, Right};
    let start = Engine::with_view().eye();
    let reach = start.translation.length();
    let second = 60.0;
    let left = start.translation - start.right() * reach;
    let rows: [(&str, MouseButton, &[KeyCode], Vec2, Vec3); 8] = [
        (
            "orbit",
            Left,
            &[],
            vec2(100.0, 0.0),
            Quat::from_rotation_y(-0.8) * start.translation,
        ),
        // Past the edge of a view that is 1280 wide, where the pointer's place would end.
        (
            "orbit far",
            Left,
            &[],
            vec2(2000.0, 0.0),
            Quat::from_rotation_y(-16.0) * start.translation,
        ),
        ("pan", Middle, &[], vec2(50.0, 30.0), Vec3::NAN),
        (
            "shift pan",
            Left,
            &[KeyCode::ShiftLeft],
            vec2(50.0, 30.0),
            Vec3::NAN,
        ),
        ("look", Right, &[], vec2(40.0, 10.0), start.translation),
        ("fly on", Right, &[KeyCode::KeyW], Vec2::ZERO, Vec3::ZERO),
        ("fly left", Right, &[KeyCode::KeyA], Vec2::ZERO, left),
        (
            "fly nowhere",
            Right,
            &[KeyCode::KeyE, KeyCode::KeyQ],
            Vec2::ZERO,
            start.translation,
        ),
    ];
    for (what, button, keys, motion, place) in rows {
        let mut engine = Engine::with_view();
        engine.point(640.0, 360.0);
        let (scene, status) = (engine.scene(), engine.status());
        for key in keys {
            engine.key(*key, ButtonState::Pressed);
        }
        engine.press(button, ButtonState::Pressed);
        for _ in 0..second as usize {
            engine.motion(motion.x / second, motion.y / second);
            engine.0.update();
        }
        // The pointer leaves the view, which hides its place; the release comes all the same.
        engine.point(-50.0, 360.0);
        let eye = engine.eye();
        match place.is_nan() {
            // The pivot follows the pointer.
            true => {
                let seen = engine.seen_at(Vec3::ZERO);
                assert!(
                    seen.distance(vec2(640.0, 360.0) + motion) < 0.5,
                    "{what}: {seen}"
                );
                assert!(eye.rotation.angle_between(start.rotation) < 1e-3, "{what}");
            }
            // One frame more passed while the pointer left.
            false => {
                let off = eye.translation.distance(place);
                assert!(
                    off < reach / second * 1.5,
                    "{what}: {eye:?} is not at {place}"
                );
            }
        }
        engine.press(button, ButtonState::Released);
        let still = engine.eye();
        engine.motion(100.0, 100.0);
        engine.0.update();
        assert_eq!(engine.eye(), still, "{what}: let go");
        assert_eq!((engine.scene(), engine.status()), (scene, status), "{what}");
    }
}

#[test]
fn the_wheel_goes_to_what_is_under_the_pointer() {
    let mut engine = Engine::with_view();
    engine.spawn(
        json!({"Shape": {"Sphere": {"radius": 1}}, "Transform": {"translation": [3, 1, 0]}}),
    );
    engine.0.update();
    let at = engine.seen_at(vec3(3.0, 1.0, 0.0));
    engine.point(at.x, at.y);
    let pick = json!({"do": "pick", "x": at.x, "y": at.y});
    let picked = |engine: &mut Engine| match engine.call(pick.clone()) {
        Reply::Picked(Some(picked)) => Vec3::from(picked.point),
        other => panic!("{other:?}"),
    };
    let (point, before) = (picked(&mut engine), engine.eye());
    for (lines, left) in [(1.0, 0.9), (-1.0, 1.0)] {
        engine.0.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: lines,
            window: bevy::prelude::Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        engine.0.update();
        let distance = engine.eye().translation.distance(point);
        let expected = before.translation.distance(point) * left;
        assert!((distance - expected).abs() < 1e-2, "{distance} {expected}");
        assert!(engine.seen_at(point).distance(at) < 0.1);
        assert!(picked(&mut engine).distance(point) < 1e-2);
    }
}

/// Neither before Play, nor while a game without a camera is shown through the editor's.
#[test]
fn moving_the_view_is_no_input_to_the_game_and_the_games_input_does_not_move_the_view() {
    let mut engine = Engine::with(|app| {
        app.insert_resource(Screen::Editor)
            .init_resource::<Heard>()
            .add_systems(FixedUpdate, hear);
    });
    engine.call(json!({"do": "new_scene"}));
    engine.point(640.0, 360.0);
    engine.key(KeyCode::KeyW, ButtonState::Pressed);
    engine.press(MouseButton::Right, ButtonState::Pressed);
    engine.motion(30.0, 0.0);
    engine.0.update();
    engine.call(json!({"do": "play"}));
    for _ in 0..3 {
        engine.0.update();
    }
    let eye = engine.eye();
    assert_eq!(
        std::mem::take(&mut engine.0.world_mut().resource_mut::<Heard>().0),
        0
    );
    engine.motion(30.0, 0.0);
    for _ in 0..3 {
        engine.0.update();
    }
    assert!(
        engine.0.world().resource::<Heard>().0 > 0,
        "now it is the game's"
    );
    assert_eq!(engine.eye(), eye);
}

/// The ticks that had any input.
#[derive(Resource, Default)]
struct Heard(usize);

fn hear(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut heard: ResMut<Heard>,
) {
    let quiet = keys.get_pressed().next().is_none()
        && buttons.get_pressed().next().is_none()
        && motion.delta == Vec2::ZERO;
    heard.0 += usize::from(!quiet);
}

/// In one go with the spawn, whose bounds are not worked out yet.
#[test]
fn focus_brings_the_entities_near_enough_to_fill_the_view() {
    let far = json!([300, 20, -70]);
    let rows = [
        (
            "a box",
            json!([{"Shape": {"Cuboid": {"size": [1, 2, 1]}}, "Transform": {"translation": far}}]),
            [300.0, 20.0, -70.0],
        ),
        (
            "a hall",
            json!([{"Shape": {"Cuboid": {"size": [90, 20, 60]}}, "Transform": {"translation": far}}]),
            [300.0, 20.0, -70.0],
        ),
        (
            "two together",
            json!([
            {"Shape": {}, "Transform": {"translation": [10, 0, 0]}},
            {"Shape": {}, "Transform": {"translation": [16, 0, 0]}}]),
            [13.0, 0.0, 0.0],
        ),
        // It has no bounds of its own.
        (
            "a light",
            json!([{"PointLight": {}, "Transform": {"translation": far}}]),
            [300.0, 20.0, -70.0],
        ),
    ];
    for (what, entities, middle) in rows {
        let mut engine = Engine::with_view();
        let mut commands: Vec<_> = (entities.as_array().unwrap().iter())
            .map(|components| command(json!({"do": "spawn", "components": components})))
            .collect();
        let ids: Vec<usize> = (0..commands.len()).collect();
        commands.push(command(json!({"do": "focus", "ids": ids})));
        for answer in engine.ask_all(commands) {
            answer.unwrap();
        }
        let revision = engine.status().revision;
        let world = engine.0.world_mut();
        let eye = *world
            .query_filtered::<&Transform, With<TransformGizmoCamera>>()
            .single(world)
            .unwrap();
        let to = Vec3::from(middle) - eye.translation;
        assert!(
            to.normalize().dot(*eye.forward()) > 0.9999,
            "{what} is in the middle"
        );
        // What the eye sees, seen from a viewpoint in its place. The light shows nothing.
        let at = eye.translation + *eye.forward();
        let from = json!({"eye": eye.translation.to_array(), "at": at.to_array()});
        let Reply::Seen(seen) = engine.call(json!({"do": "look", "from": from})) else {
            panic!()
        };
        let rect = seen
            .iter()
            .map(|seen| Rect::new(seen.rect[0], seen.rect[1], seen.rect[2], seen.rect[3]));
        match rect.reduce(|a, b| a.union(b)) {
            Some(rect) => {
                assert!(
                    rect.min.min_element() > 0.0 && rect.max.x < 1280.0 && rect.max.y < 720.0,
                    "{what}: {rect:?}"
                );
                assert!(
                    rect.width() > 600.0 || rect.height() > 340.0,
                    "{what}: {rect:?}"
                );
            }
            None => assert!(to.length() < 2.0, "{what}: {to}"),
        }
        assert_eq!(engine.status().revision, revision, "the scene is as it was");
    }
}

#[test]
fn a_click_chooses_and_a_drag_of_the_gizmo_is_one_edit() {
    let mut engine = Engine::with_view();
    // The view's camera starts 8 m before the origin, 3 m up. The parent is turned, so the gizmo's axes are not its own.
    let parent = engine.spawn(
        json!({"Transform": {"rotation": [0, 0.70710677, 0, 0.70710677], "scale": [2, 2, 2]}}),
    );
    let Reply::Spawned(child) =
        engine.call(json!({"do": "spawn", "parent": parent, "components": {"Shape": {"Cuboid": {"size": [0.25, 0.25, 0.25]}}}}))
    else {
        panic!()
    };
    engine.0.update();
    engine.point(640.0, 360.0);
    engine.button(ButtonState::Pressed);
    engine.button(ButtonState::Released);
    assert_eq!(engine.status().selected, [child]);

    engine.call(json!({"do": "use_tool", "tool": "move"}));
    engine.0.update();
    // A handle to the right of the middle is the X axis.
    engine.point(690.0, 360.0);
    engine.0.update();
    assert!(
        engine
            .0
            .world()
            .resource::<TransformGizmoState>()
            .hovered_axis
            .is_some()
    );
    let (scene, before) = (engine.scene(), engine.status());
    engine.button(ButtonState::Pressed);
    for x in [700.0, 720.0, 740.0] {
        engine.point(x, 360.0);
    }
    engine.0.update();
    assert!(
        engine.status().revision > before.revision,
        "the editor hears of the motion"
    );
    engine.button(ButtonState::Released);
    engine.0.update();
    let moved = engine.get(child).components["Transform"]["translation"].clone();
    let [x, y, z]: [f64; 3] = serde_json::from_value(moved).unwrap();
    // Along the world's X, which is the parent's Z.
    assert!(x.abs() < 1e-4 && y.abs() < 1e-4 && z > 0.05, "{x} {y} {z}");
    assert_eq!(engine.status().tool, Tool::Move);
    engine.call(json!({"do": "undo"}));
    assert_eq!(engine.scene(), scene);
    assert_eq!(engine.status().can_undo, before.can_undo);

    // Of a model first the whole, then its part.
    engine.call(json!({"do": "new_scene"}));
    let dir = tempfile::tempdir().unwrap();
    let cube = glb(json!([{"name": "Cube", "mesh": 0}]), json!({}));
    put(dir.path(), "cube.glb", &cube);
    engine.0.insert_resource(Project(dir.path().into()));
    let model = engine.spawn(json!({"Model": "cube.glb"}));
    // It waits until the model is there.
    engine.call(json!({"do": "pick", "x": 1, "y": 1}));
    engine.0.update();
    // Its gizmo would be in the way.
    engine.call(json!({"do": "use_tool", "tool": "select"}));
    let mut click = |x, y| {
        engine.point(x, y);
        engine.0.update();
        engine.button(ButtonState::Pressed);
        engine.button(ButtonState::Released);
        engine.status().selected
    };
    assert_eq!(click(640.0, 360.0), [model]);
    let part = click(640.0, 360.0);
    assert!(part[0].is_inner(), "{part:?}");
    assert_eq!(click(640.0, 360.0), part);
    assert_eq!(click(20.0, 20.0), []);
    assert_eq!(click(640.0, 360.0), [model]);

    // A click beside everything chooses nothing.
    engine.point(20.0, 20.0);
    engine.0.update();
    engine.button(ButtonState::Pressed);
    engine.button(ButtonState::Released);
    assert_eq!(engine.status().selected, []);
}

#[test]
fn save_makes_the_directories_that_are_missing_in_the_project_only() {
    let (project, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut engine = furnished();
    engine.0.insert_resource(Project(project.path().into()));
    let rows = [
        (project.path().join("scenes/rooms/x.bsn"), true),
        (elsewhere.path().join("new/x.bsn"), false),
        (project.path().join("../outside_the_project/x.bsn"), false),
    ];
    for (path, saves) in rows {
        let save = json!({"do": "save", "path": path});
        if saves {
            engine.call(save);
        } else {
            engine.refused(save);
        }
        assert_eq!(path.exists(), saves, "{path:?}");
    }
}
