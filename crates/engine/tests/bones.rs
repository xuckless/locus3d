//! The bones of a model: its meshes bend with them, however the engine keeps them.

mod common;
#[path = "common/model.rs"]
mod model;
#[path = "common/puppet.rs"]
mod puppet;

use std::time::Duration;

use bevy::camera::primitives::Aabb;
use bevy::math::Vec3A;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use common::Engine;
use locus_engine::TICK_HZ;
use locus_engine::bones::{Bones, Folding, Skin};
use locus_engine::script::Project;
use locus_protocol::Entity as Shown;
use serde_json::{Value, json};

/// The bones of the puppet in the order of its skin.
const BONES: [&str; 4] = ["Root", "Hips", "Head", "Hat"];

fn engine(project: &std::path::Path) -> Engine {
    let (json, bin) = puppet::puppet();
    model::put(project, "puppet.glb", &model::pack(&json, &bin));
    let mut engine = Engine::with(|app| {
        app.insert_resource(Project(project.into()));
    });
    engine.call(json!({"do": "new_scene"}));
    engine
}

#[test]
fn meshes_and_their_boxes_go_with_the_bones() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = engine(dir.path());
    engine.spawn(json!({"Model": "puppet.glb", "Transform": {"translation": [5, 0, 0]}}));
    let head = engine.named("Head");
    let turned = json!({"translation": [0, 1, 2], "rotation": [0, 0, 1, 0]});
    engine.call(json!({"do": "insert", "id": head, "components": {"Transform": turned}}));
    // Waits for the model.
    engine.call(json!({"do": "cast", "from": [0, 9, 0], "direction": [0, -1, 0]}));
    engine.0.update();
    let world = engine.0.world_mut();
    let mut bones = world.query::<(&Name, &GlobalTransform)>();
    let places = BONES.map(|bone| {
        let found = bones.iter(world).find(|(name, _)| name.as_str() == bone);
        found.unwrap().1.affine()
    });
    let mut parts = world.query::<(&Skin, &SkinnedMesh, &Mesh3d, &Aabb, &GlobalTransform)>();
    let mut middles = Vec::new();
    for (skin, own, mesh, around, place) in parts.iter(world) {
        let bones = world.get::<Bones>(skin.figure).unwrap();
        let binds = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
        let binds = binds.get(&own.inverse_bindposes).unwrap();
        let matrices: Vec<Mat4> = skin.matrices(bones, binds).map(Option::unwrap).collect();
        let right = places.iter().zip(&binds[..]);
        let right: Vec<Mat4> = right.map(|(place, bind)| *place * *bind).collect();
        assert_eq!(matrices, right);
        assert!(world.resource::<Assets<Mesh>>().contains(mesh));
        let middle = place.affine().transform_point3a(around.center);
        middles.push(middle.round());
    }
    middles.sort_by(|a, b| a.z.total_cmp(&b.z));
    // The lower ball is where it was, a metre up, and the upper one is with the head, two up and two ahead: a model
    // looks along +Z and the engine along -Z.
    assert_eq!(
        middles,
        [Vec3A::new(5.0, 2.0, -2.0), Vec3A::new(5.0, 1.0, 0.0)]
    );
}

/// The puppet with an arm of three bones on its hips, which swings all the while, as does the head.
fn lively() -> Vec<u8> {
    let (mut json, mut bin) = puppet::puppet();
    let mut accessor = |values: &[f32], shape: &str, wide: usize| {
        let views = json["bufferViews"].as_array_mut().unwrap();
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": values.len() * 4}));
        let view = views.len() - 1;
        bin.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        let accessors = json["accessors"].as_array_mut().unwrap();
        accessors.push(json!({"bufferView": view, "componentType": 5126, "count": values.len() / wide, "type": shape, "min": &values[..wide], "max": &values[values.len() - wide..]}));
        accessors.len() - 1
    };
    let times = accessor(&[0.0, 0.5], "SCALAR", 1);
    let rises = accessor(&[0.0, 1.0, 0.0, 0.5, 1.5, 0.0], "VEC3", 3);
    let turns = accessor(&[0.0, 0.0, 0.0, 1.0, 0.6, 0.0, 0.0, 0.8], "VEC4", 4);
    let samplers = [rises, turns].map(|output| json!({"input": times, "output": output}));
    let channels = [
        (3, "translation", 0),
        (4, "rotation", 1),
        (6, "rotation", 1),
        (7, "rotation", 1),
    ]
    .map(
        |(node, path, sampler)| json!({"sampler": sampler, "target": {"node": node, "path": path}}),
    );
    json["animations"] = json!([{"name": "Dance", "samplers": samplers, "channels": channels}]);
    let nodes = json["nodes"].as_array_mut().unwrap();
    nodes[3]["children"] = json!([4, 6]);
    for (name, children) in [
        ("Arm", json!([7])),
        ("Hand", json!([8])),
        ("Thumb", json!(null)),
    ] {
        // As Blender writes what a person noted on a bone.
        let extras = json!({"note": name});
        let mut node = json!({"name": name, "translation": [0.5, 0, 0], "children": children, "extras": extras});
        if children.is_null() {
            node.as_object_mut().unwrap().remove("children");
        }
        nodes.push(node);
    }
    (json["skins"].as_array_mut().unwrap()).push(json!({"joints": [6, 7, 8]}));
    json["buffers"][0]["byteLength"] = bin.len().into();
    model::pack(&json, &bin)
}

/// All that commands say of the scene, and what the corners of its meshes are multiplied with.
fn state(engine: &mut Engine) -> (Vec<Shown>, Vec<Mat4>) {
    let scene = engine.scene();
    let world = engine.0.world_mut();
    let mut parts = world.query::<(&Skin, &SkinnedMesh)>();
    let binds = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
    let of = |(skin, own): (&Skin, &SkinnedMesh)| {
        let bones = world.get::<Bones>(skin.figure).unwrap();
        let matrices = skin.matrices(bones, binds.get(&own.inverse_bindposes).unwrap());
        matrices.flatten().collect::<Vec<Mat4>>()
    };
    let matrices = parts.iter(world).flat_map(of).collect();
    (scene, matrices)
}

/// The bones that are entities.
fn awake(engine: &mut Engine) -> Vec<String> {
    let world = engine.0.world_mut();
    let mut named = world.query::<&Name>();
    let bones = ["Root", "Hips", "Head", "Hat", "Arm", "Hand", "Thumb"];
    let there: Vec<&str> = named.iter(world).map(Name::as_str).collect();
    let awake = bones.into_iter().filter(|bone| there.contains(bone));
    awake.map(str::to_owned).collect()
}

#[test]
fn a_folded_bone_is_like_any_other() {
    let place = json!({"Transform": {"translation": [0, 3, 0]}});
    let keys = [(0.0, [0, 1, 0]), (0.5, [0, 2, 1])]
        .map(|(seconds, to)| json!({"seconds": seconds, "value": {"Numbers": to}}));
    let track =
        json!({"entity": "BONE", "component": "Transform", "path": "translation", "keys": keys});
    // What is done to a bone while the game runs, and which are entities then. `BONE` stands for its id.
    let rows: [(&str, &str, Value, &[&str]); 11] = [
        ("nothing", "Head", json!({"do": "status"}), &[]),
        ("read", "Head", json!({"do": "get", "id": "BONE"}), &[]),
        (
            "framed",
            "Head",
            json!({"do": "query", "with": ["Transform"]}),
            &[],
        ),
        (
            "moved",
            "Arm",
            json!({"do": "insert", "id": "BONE", "components": place}),
            &["Root", "Hips", "Arm"],
        ),
        (
            "lit",
            "Hand",
            json!({"do": "insert", "id": "BONE", "components": {"PointLight": {}}}),
            &["Root", "Hips", "Arm", "Hand"],
        ),
        (
            "chosen",
            "Hips",
            json!({"do": "select", "ids": ["BONE"]}),
            &["Root", "Hips"],
        ),
        (
            "hidden",
            "Head",
            json!({"do": "set", "id": "BONE", "component": "Visibility", "path": "", "value": "Hidden"}),
            &["Root", "Hips", "Head"],
        ),
        (
            "taken away",
            "Head",
            json!({"do": "despawn", "id": "BONE"}),
            &["Root", "Hips"],
        ),
        (
            "hung elsewhere",
            "Arm",
            json!({"do": "reparent", "id": "BONE", "parent": null}),
            &["Root", "Hips", "Arm", "Hand", "Thumb"],
        ),
        (
            "held to",
            "Hat",
            json!({"do": "spawn", "parent": "BONE", "components": {"Name": "Feather"}}),
            &["Root", "Hips", "Head", "Hat"],
        ),
        (
            "moved by a timeline",
            "Hat",
            json!({"do": "spawn", "components": {"Timeline": {"playing": true, "tracks": [track]}}}),
            &["Root", "Hips", "Head", "Hat"],
        ),
    ];
    for (label, bone, command, expected) in rows {
        let dir = tempfile::tempdir().unwrap();
        model::put(dir.path(), "lively.glb", &lively());
        let runs =
            [Folding::WhilePlaying, Folding::Never].map(|folding| {
                let mut engine = Engine::with(|app| {
                    app.insert_resource(Project(dir.path().into()))
                        .insert_resource(folding);
                });
                engine.call(json!({"do": "new_scene"}));
                engine.spawn(json!({
                    "Model": "lively.glb",
                    "Animation": {"name": "Dance"},
                    "Transform": {"translation": [5, 0, 0], "rotation": [0, 0.6, 0, 0.8]},
                }));
                let id = engine.named(bone);
                let command = command.to_string().replace("\"BONE\"", &id.0.to_string());
                let command: Value = serde_json::from_str(&command).unwrap();
                let mut seen = Vec::new();
                engine.call(json!({"do": "pause"}));
                for doing in [None, Some(&command), None] {
                    if let Some(command) = doing {
                        engine.call(command.clone());
                    }
                    engine.call(json!({"do": "step", "ticks": 7}));
                    engine.0.update();
                    seen.push(state(&mut engine));
                }
                // And between two ticks.
                engine.0.insert_resource(TimeUpdateStrategy::ManualDuration(
                    Duration::from_secs_f64(0.4 / TICK_HZ),
                ));
                engine.call(json!({"do": "play"}));
                for _ in 0..7 {
                    engine.0.update();
                    seen.push((Vec::new(), state(&mut engine).1));
                }
                let awake = awake(&mut engine);
                engine.call(json!({"do": "stop"}));
                seen.push(state(&mut engine));
                (seen, awake)
            });
        let [(folded, awake), (plain, _)] = runs;
        assert_eq!(awake, expected, "{label}");
        for (at, (folded, plain)) in folded.iter().zip(&plain).enumerate() {
            assert_eq!(folded.0, plain.0, "{label}, {at}");
            assert_eq!(folded.1.len(), plain.1.len(), "{label}, {at}");
            for (one, other) in folded.1.iter().zip(&plain.1) {
                assert!(
                    one.abs_diff_eq(*other, 1e-4),
                    "{label}, {at}: {one} {other}"
                );
            }
        }
    }
}

#[test]
fn a_game_with_folded_bones_is_saved_and_loaded() {
    let dir = tempfile::tempdir().unwrap();
    model::put(dir.path(), "lively.glb", &lively());
    let mut engine = Engine::with(|app| {
        app.insert_resource(Project(dir.path().into()));
    });
    engine.call(json!({"do": "new_scene"}));
    engine.spawn(json!({"Model": "lively.glb", "Animation": {"name": "Dance"}}));
    engine.call(json!({"do": "pause"}));
    engine.call(json!({"do": "step", "ticks": 11}));
    engine.call(json!({"do": "save_game", "name": "one"}));
    let goes_on = |engine: &mut Engine| {
        engine.call(json!({"do": "step", "ticks": 9}));
        engine.0.update();
        assert_eq!(awake(engine), [""; 0]);
        state(engine)
    };
    let first = goes_on(&mut engine);
    engine.call(json!({"do": "load_game", "name": "one"}));
    let again = goes_on(&mut engine);
    assert_eq!(first.0, again.0);
    for (one, other) in first.1.iter().zip(&again.1) {
        assert!(one.abs_diff_eq(*other, 1e-4), "{one} {other}");
    }
}
