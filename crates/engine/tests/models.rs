//! Models: what comes of a glTF file, what is kept of a change, and what a new version of the file does.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;

use avian3d::prelude::ComputedMass;
use bevy::prelude::*;
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Mode, Reply};
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A crate three metres up that falls, with a lid, and a floor; both are as solid as they are seen.
fn yard(height: f32) -> Value {
    json!([
        {"name": "Crate", "mesh": 0, "children": [1], "translation": [4, height, 1], "extras": {"locus": {"RigidBody": "Dynamic", "Solid": "AsSeen"}}},
        {"name": "Lid", "mesh": 0, "translation": [0, 1.5, 0], "scale": [1, 0.5, 1]},
        {"name": "Floor", "mesh": 0, "translation": [0, -1, 0], "scale": [20, 1, 20], "extras": {"locus": {"RigidBody": "Static", "Solid": "AsSeen"}}},
    ])
}

fn project(nodes: Value) -> (Engine, TempDir, Id) {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "yard.glb", &glb(nodes, json!({})));
    let mut engine = Engine::new();
    engine.0.insert_resource(Project(dir.path().into()));
    let yard = engine.spawn(json!({"Name": "Yard", "Model": "yard.glb"}));
    (engine, dir, yard)
}

fn find(engine: &mut Engine, name: &str) -> Id {
    let scene = engine.scene();
    let found = scene
        .iter()
        .find(|entity| entity.name.as_deref() == Some(name));
    found.unwrap_or_else(|| panic!("{name} in {scene:?}")).id
}

fn names(engine: &mut Engine) -> Vec<String> {
    let mut names: Vec<String> = (engine.scene().into_iter())
        .map(|entity| entity.name.unwrap_or_default())
        .collect();
    names.sort();
    names
}

fn set(id: Id, path: &str, value: Value) -> Value {
    json!({"do": "set", "id": id, "component": "Transform", "path": path, "value": value})
}

/// What a line down at a place hits, and how high.
fn below(engine: &mut Engine, x: f32, z: f32) -> Option<(Id, f32)> {
    let cast = json!({"do": "cast", "from": [x, 50, z], "direction": [0, -1, 0]});
    let Reply::Hit(hit) = engine.call(cast) else {
        panic!("a cast answers with a hit");
    };
    hit.map(|hit| (hit.id, (hit.point[1] * 100.0).round() / 100.0))
}

fn height(engine: &mut Engine, id: Id) -> f64 {
    engine.get(id).components["Transform"]["translation"][1]
        .as_f64()
        .unwrap()
}

#[test]
fn a_models_nodes_are_entities_that_keep_only_what_differs() {
    let (mut engine, dir, yard) = project(yard(3.0));
    // At once, before anything is loaded.
    assert_eq!(
        names(&mut engine),
        ["Crate", "Floor", "Lid", "Scene", "Yard"]
    );
    let [top, crate_, lid] = ["Scene", "Crate", "Lid"].map(|name| find(&mut engine, name));
    assert_eq!(engine.get(lid).parent, Some(crate_));
    assert_eq!(engine.get(crate_).parent, Some(top));
    assert_eq!(engine.get(top).parent, Some(yard));
    assert_eq!(engine.get(crate_).components["RigidBody"], "Dynamic");
    assert_eq!(
        [top, crate_, lid].map(|id| id.0),
        // Scene files hold them: they must never change.
        [8816577308433246, 8902357192510677, 4859486470084137]
    );

    // glTF's front, +Z, is the engine's, -Z.
    assert_eq!(below(&mut engine, -4.0, -1.0), Some((lid, 5.0)));
    assert_eq!(below(&mut engine, 4.0, 1.0).map(|hit| hit.1), Some(0.0));

    engine.call(set(crate_, "translation.x", json!(8)));
    engine.call(json!({"do": "remove", "id": crate_, "components": ["Solid"]}));
    engine.call(json!({"do": "spawn", "parent": lid, "components": {"Name": "Cat"}}));
    assert_eq!(below(&mut engine, -8.0, -1.0), Some((lid, 5.0)));
    let scene = engine.scene();
    let path = dir.path().join("world.bsn");
    engine.call(json!({"do": "save", "path": path}));
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        !text.contains("Floor") && !text.contains("Dynamic"),
        "{text}"
    );
    let ways: [&[Value]; 4] = [
        &[json!({"do": "open", "path": path})],
        &[
            json!({"do": "pause"}),
            json!({"do": "step", "ticks": 3}),
            json!({"do": "despawn", "id": lid}),
            json!({"do": "stop"}),
        ],
        &[json!({"do": "despawn", "id": yard}), json!({"do": "undo"})],
        &[
            json!({"do": "remove", "id": yard, "components": ["Model"]}),
            json!({"do": "undo"}),
        ],
    ];
    for way in ways {
        for command in way {
            engine.call(command.clone());
        }
        assert_eq!(engine.scene(), scene, "after {way:?}");
        assert_eq!(
            below(&mut engine, -8.0, -1.0),
            Some((lid, 5.0)),
            "after {way:?}"
        );
    }

    let nosy = json!({"images": [{"uri": "../../private.png"}]});
    put(dir.path(), "nosy.glb", &glb(self::yard(3.0), nosy));
    let rows = [
        (
            json!({"do": "spawn", "components": {"Model": "nosy.glb"}}),
            "not in the project",
        ),
        (
            json!({"do": "despawn", "id": lid}),
            "part of assets/yard.glb",
        ),
        (
            json!({"do": "insert", "id": yard, "components": {"Instance": "world.bsn"}}),
            "not both",
        ),
        (
            json!({"do": "spawn", "components": {"Model": "gone.glb"}}),
            "gone.glb",
        ),
        (
            json!({"do": "spawn", "components": {"Model": "yard.glb#Scene1"}}),
            "no Scene1",
        ),
        (
            json!({"do": "spawn", "components": {"Model": "../yard.glb"}}),
            "inside the project",
        ),
        (
            json!({"do": "spawn", "components": {"Model": "yard.png"}}),
            "models/tree.glb",
        ),
        (json!({"do": "animations", "id": lid}), "no Model"),
    ];
    for (command, reason) in rows {
        let error = engine.refused(command.clone()).to_string();
        assert!(error.contains(reason), "{command}: {error}");
        assert_eq!(engine.scene(), scene, "{command}");
    }
}

#[test]
fn a_new_version_shows_in_every_mode_and_a_broken_one_does_not() {
    for mode in [Mode::Edit, Mode::Paused] {
        let (mut engine, dir, _) = project(yard(3.0));
        let [crate_, lid] = ["Crate", "Lid"].map(|name| find(&mut engine, name));
        engine.enter(mode);
        engine.call(set(lid, "translation.x", json!(1)));
        assert_eq!(below(&mut engine, -4.5, -1.0), Some((lid, 5.0)), "{mode:?}");

        put(dir.path(), "yard.glb", &glb(yard(9.0), json!({})));
        engine.0.update();
        assert_eq!(height(&mut engine, crate_), 9.0, "{mode:?}");
        assert_eq!(
            below(&mut engine, -4.5, -1.0),
            Some((lid, 11.0)),
            "{mode:?}"
        );

        // Only the look is new.
        let mut nodes = yard(9.0);
        nodes[1]["mesh"] = json!(1);
        put(dir.path(), "yard.glb", &glb(nodes, json!({})));
        engine.0.update();
        assert_ne!(
            below(&mut engine, -4.5, -1.0),
            Some((lid, 11.0)),
            "{mode:?}"
        );

        let whole = glb(yard(5.0), json!({}));
        let scene = engine.scene();
        for broken in [&whole[..whole.len() - 9], &whole[..40], b"", b"{}"] {
            put(dir.path(), "yard.glb", broken);
            engine.0.update();
            assert_eq!(engine.scene(), scene, "{mode:?}");
        }
        fs::remove_file(dir.path().join("assets/yard.glb")).unwrap();
        engine.0.update();
        assert_eq!(engine.scene(), scene, "{mode:?}");

        // One node by another name, one gone, one new.
        let path = dir.path().join("world.bsn");
        let mut nodes = yard(5.0);
        nodes[1]["name"] = json!("Cover");
        nodes[2]["name"] = json!("Ground");
        if mode == Mode::Edit {
            engine.call(json!({"do": "save", "path": path}));
        }
        put(dir.path(), "yard.glb", &glb(nodes, json!({})));
        engine.0.update();
        assert_eq!(
            names(&mut engine),
            ["Cover", "Crate", "Ground", "Scene", "Yard"]
        );
        assert_eq!(height(&mut engine, crate_), 5.0);
        let cover = find(&mut engine, "Cover");
        assert_eq!(below(&mut engine, -4.0, -1.0), Some((cover, 7.0)));
        if mode == Mode::Edit {
            // The scene's file has not lost what was changed on the lid.
            put(dir.path(), "yard.glb", &whole);
            engine.call(json!({"do": "open", "path": path}));
            assert_eq!(
                engine.get(lid).components["Transform"]["translation"][0],
                1.0
            );
        }
    }
}

#[test]
fn a_running_game_keeps_what_it_did_to_a_model() {
    let (mut engine, dir, _) = project(yard(9.0));
    let [crate_, lid, floor] = ["Crate", "Lid", "Floor"].map(|name| find(&mut engine, name));
    engine.call(json!({"do": "pause"}));
    engine.call(json!({"do": "step", "ticks": 30}));
    engine.call(json!({"do": "despawn", "id": lid}));
    let fallen = height(&mut engine, crate_);
    assert!(fallen < 8.9, "{fallen}");
    let mut nodes = yard(3.0);
    nodes[2]["translation"] = json!([0, -2, 0]);
    put(dir.path(), "yard.glb", &glb(nodes, json!({})));
    engine.0.update();
    assert_eq!(height(&mut engine, crate_), fallen);
    assert_eq!(height(&mut engine, floor), -2.0);
    assert_eq!(
        engine.refused(json!({"do": "get", "id": lid})),
        CommandError::NoEntity(lid)
    );
    engine.call(json!({"do": "step", "ticks": 1}));
    assert!(
        height(&mut engine, crate_) < fallen - 0.05,
        "it falls on as fast"
    );
    engine.call(json!({"do": "stop"}));
    assert_eq!(height(&mut engine, crate_), 3.0);
    assert_eq!(engine.get(lid).parent, Some(crate_));
}

#[test]
fn a_mesh_is_solid_by_the_body_it_is_of() {
    // Each comes to rest on the floor at the height of its middle, or falls for ever.
    let node = |components: Value, mesh: u32| json!({"name": "Thing", "mesh": mesh, "translation": [0, 4, 0], "extras": {"locus": components}});
    let ball = json!({"Of": {"Sphere": {"radius": 0.5}}});
    let above = json!({"At": {"shape": {"Sphere": {"radius": 0.5}}, "center": [0, 1, 0]}});
    let rows = [
        (
            "a hull",
            node(json!({"RigidBody": "Dynamic", "Solid": "AsSeen"}), 0),
            Some(1.0),
        ),
        (
            "another form",
            node(json!({"RigidBody": "Dynamic", "Solid": ball}), 0),
            Some(0.5),
        ),
        (
            "a form above its middle",
            node(json!({"RigidBody": "Dynamic", "Solid": above}), 0),
            Some(-0.5),
        ),
        (
            "flat, so none",
            node(json!({"RigidBody": "Dynamic", "Solid": "AsSeen"}), 1),
            None,
        ),
    ];
    let slab = json!({"name": "Floor", "mesh": 0, "translation": [0, -1, 0], "scale": [20, 1, 20], "extras": {"locus": {"RigidBody": "Static", "Solid": "AsSeen"}}});
    for (what, thing, rest) in rows {
        let mut places = Vec::new();
        for _ in 0..2 {
            let (mut engine, _dir, _) = project(json!([thing, slab]));
            let id = find(&mut engine, "Thing");
            engine.call(json!({"do": "pause"}));
            engine.call(json!({"do": "step", "ticks": 240}));
            places.push(engine.get(id).components["Transform"].clone());
        }
        assert_eq!(places[0], places[1], "{what}: every run is the same");
        let height = places[0]["translation"][1].as_f64().unwrap();
        match rest {
            Some(rest) => assert!((height - rest).abs() < 0.05, "{what}: {height}"),
            None => assert!(height < -20.0, "{what}: {height}"),
        }
    }
}

#[test]
fn a_body_weighs_what_it_says() {
    let mut engine = Engine::new();
    let crate_ = engine.spawn(json!({"Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic"}));
    let mut weighs = |command: Value| {
        engine.call(command);
        engine.call(json!({"do": "pause"}));
        engine.call(json!({"do": "step", "ticks": 1}));
        let mut bodies = engine.0.world_mut().query::<&ComputedMass>();
        let mass = bodies.single(engine.0.world()).unwrap().value();
        engine.call(json!({"do": "stop"}));
        mass
    };
    let mass = |mass: f32| json!({"do": "insert", "id": crate_, "components": {"Mass": mass}});
    assert_eq!(weighs(json!({"do": "status"})), 1.0);
    assert_eq!(weighs(mass(80.0)), 80.0);
    assert_eq!(weighs(json!({"do": "undo"})), 1.0);
    let joint = json!({"Joint": {"min": [0, 0, 0], "max": [140, 0, 0]}});
    engine.call(json!({"do": "insert", "id": crate_, "components": joint}));
    for (path, value) in [("max.x", 181), ("min.y", 1)] {
        engine.refused(
            json!({"do": "set", "id": crate_, "component": "Joint", "path": path, "value": value}),
        );
    }
    engine.refused(mass(0.0));
}

#[test]
fn a_whole_model_is_solid() {
    let man =
        json!([{"name": "Foot", "mesh": 0}, {"name": "Head", "mesh": 0, "translation": [0, 2, 0]}]);
    let (mut engine, _dir, id) = project(man);
    let solid = json!({"RigidBody": "Static", "Solid": "AsSeen"});
    engine.call(json!({"do": "insert", "id": id, "components": solid}));
    let ball = engine.spawn(json!({"Shape": {"Sphere": {"radius": 0.5}}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Transform": {"translation": [0, 5, 0]}}));
    engine.call(json!({"do": "pause"}));
    engine.call(json!({"do": "step", "ticks": 120}));
    let rest = height(&mut engine, ball);
    assert!((rest - 3.5).abs() < 0.05, "{rest}");
}

#[test]
fn what_was_changed_on_a_node_is_told_and_taken_back() {
    let (mut engine, _dir, yard) = project(yard(3.0));
    let crate_ = find(&mut engine, "Crate");
    let before = engine.get(crate_);
    assert!(before.changed.is_empty());
    engine.call(set(crate_, "translation.x", json!(8)));
    engine.call(json!({"do": "remove", "id": crate_, "components": ["Solid"]}));
    engine.call(json!({"do": "insert", "id": crate_, "components": {"Mass": 3}}));
    let changed = engine.get(crate_);
    assert_eq!(changed.changed, ["Mass", "Transform", "Solid"]);
    let revert =
        |components: Value| json!({"do": "revert", "id": crate_, "components": components});
    for (components, left) in [
        (json!(["Solid"]), vec!["Mass", "Transform"]),
        (json!(["Transform", "Name"]), vec!["Mass"]),
        (json!([]), vec![]),
    ] {
        engine.call(revert(components));
        assert_eq!(engine.get(crate_).changed, left);
    }
    assert_eq!(engine.get(crate_), before);
    for _ in 0..3 {
        engine.call(json!({"do": "undo"}));
    }
    assert_eq!(engine.get(crate_), changed);
    let own = json!({"do": "revert", "id": yard});
    assert!(engine.refused(own).to_string().contains("own"));
}

#[test]
fn a_models_animations_have_names() {
    let (mut engine, dir, id) = project(yard(3.0));
    let channel = json!({"sampler": 0, "target": {"node": 0, "path": "translation"}});
    let sampler = json!({"input": 3, "output": 4});
    let more = json!({"animations": [
        {"name": "Wave", "channels": [channel], "samplers": [sampler]},
        {"channels": [channel], "samplers": [sampler]},
    ]});
    for (more, expected) in [
        (json!({}), vec![]),
        (more, vec![("Wave", 1.5), ("Animation1", 1.5)]),
    ] {
        put(dir.path(), "yard.glb", &glb(yard(3.0), more));
        let Reply::Animations(found) = engine.call(json!({"do": "animations", "id": id})) else {
            panic!("a list of animations");
        };
        let found: Vec<_> = (found.iter())
            .map(|animation| (animation.name.as_str(), animation.seconds))
            .collect();
        assert_eq!(found, expected);
    }
}

#[test]
fn what_a_node_says_wrong_is_left_out() {
    let (mut engine, _dir, _) = project(json!([
        {"name": "Odd", "extras": {"locus": {"RigidBdy": "Dynamic", "Lens": {"fov": "wide"}, "Name": "Me", "Surface": {"roughness": 0.3}}}},
        {"name": "Odder", "extras": {"locus": 5}},
        {"name": "Odd"},
        {},
    ]));
    assert_eq!(
        names(&mut engine),
        ["Node3", "Odd", "Odd", "Odder", "Scene", "Yard"]
    );
    let scene = engine.scene();
    let odd: Vec<_> = (scene.iter())
        .filter(|entity| entity.name.as_deref() == Some("Odd"))
        .map(|entity| {
            entity
                .components
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        odd.contains(&vec!["Name", "Surface", "Transform", "Visibility"]),
        "{odd:?}"
    );
    assert!(
        odd.contains(&vec!["Name", "Transform", "Visibility"]),
        "{odd:?}"
    );
}

#[test]
fn a_model_in_an_instance_and_one_of_several_files() {
    let (mut engine, dir, _) = project(yard(3.0));
    engine.call(json!({"do": "save", "path": dir.path().join("yard.bsn")}));
    engine.call(json!({"do": "new_scene"}));
    engine.spawn(json!({"Instance": "yard.bsn", "Transform": {"translation": [100, 0, 0]}}));
    let [crate_, lid] = ["Crate", "Lid"].map(|name| find(&mut engine, name));
    assert_eq!(below(&mut engine, 96.0, -1.0), Some((lid, 5.0)));
    engine.call(set(crate_, "translation.x", json!(8)));
    for (mode, height) in [(Mode::Edit, 5.0), (Mode::Paused, 7.0)] {
        engine.enter(mode);
        // The crate's own place is changed here, the lid's is not.
        let mut nodes = yard(3.0);
        nodes[1]["translation"] = json!([0, height, 0]);
        put(dir.path(), "yard.glb", &glb(nodes, json!({})));
        engine.0.update();
        assert_eq!(
            below(&mut engine, 92.0, -1.0),
            Some((lid, 3.5 + height as f32)),
            "{mode:?}"
        );
    }
    engine.call(json!({"do": "stop"}));

    let whole = glb(json!([{"name": "Box", "mesh": 0}]), json!({}));
    let size = u32::from_le_bytes(whole[12..16].try_into().unwrap()) as usize;
    let (text, bin) = (&whole[20..20 + size], &whole[28 + size..]);
    let mut gltf: Value = serde_json::from_slice(text).unwrap();
    gltf["buffers"][0]["uri"] = json!("box.bin");
    put(dir.path(), "parts/box.bin", bin);
    put(dir.path(), "parts/box.gltf", gltf.to_string().as_bytes());
    engine.spawn(json!({"Model": "parts/box.gltf"}));
    assert_eq!(below(&mut engine, 0.0, 0.0).map(|hit| hit.1), Some(1.0));
    // Lower, though only the other file says so.
    let mut low = bin.to_vec();
    for corner in [2, 3, 6, 7] {
        low[corner * 12 + 4..corner * 12 + 8].copy_from_slice(&0.5_f32.to_le_bytes());
    }
    put(dir.path(), "parts/box.bin", &low);
    engine.0.update();
    assert_eq!(below(&mut engine, 0.0, 0.0).map(|hit| hit.1), Some(0.5));
}
