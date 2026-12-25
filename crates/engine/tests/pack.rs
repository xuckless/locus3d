//! A finished game: its files are packed out of a project, and all goes and looks as it does there.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;
use std::path::Path;
use std::time::Duration;

use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use common::Engine;
use image::{ImageFormat, Rgb, RgbImage};
use locus_cook::TARGETS;
use locus_engine::pack::{cook, pack};
use locus_engine::player::Game;
use locus_engine::script::Project;
use locus_engine::{Screen, pack};
use model::{glb, put};
use locus_protocol::{Reply, ScriptState};
use serde_json::{Value, json};

fn open(files: &Path) -> Engine {
    Engine::with(|app| {
        app.insert_resource(Project(files.into()))
            .insert_resource(CompressedImageFormatSupport(CompressedImageFormats::BC))
            .insert_resource(Screen::Editor);
    })
}

fn game() -> Game {
    Game {
        name: "Yard".into(),
        scene: "scenes/main.bsn".into(),
        commands: false,
    }
}

/// Plays the scene: what is there after a while, the formats of all small pictures, and the colours that are seen far away.
fn play(files: &Path) -> (Value, Vec<TextureFormat>, Vec<String>) {
    let mut engine = open(files);
    engine.call(json!({"do": "open", "path": files.join("scenes/main.bsn")}));
    engine.call(json!({"do": "pause"}));
    engine.call(json!({"do": "step", "ticks": 60}));
    let scene = json!(engine.scene());
    match engine.call(json!({"do": "scripts"})) {
        Reply::Scripts(all) => assert_eq!(all[0].state, ScriptState::Running, "{all:?}"),
        other => panic!("{other:?}"),
    }
    // What is far away, and what is cooked, comes when it is made.
    let mut last = default();
    for _ in 0..5000 {
        engine.0.update();
        let world = engine.0.world_mut();
        let images = world.resource::<Assets<Image>>().iter();
        let small = images.filter(|(_, image)| image.width() == 8);
        let mut formats: Vec<_> = small
            .map(|(_, image)| image.texture_descriptor.format)
            .collect();
        formats.sort_by_key(|format| format!("{format:?}"));
        let meshes = world.resource::<Assets<Mesh>>().iter();
        let colors = meshes.filter_map(|(_, mesh)| mesh.attribute(Mesh::ATTRIBUTE_COLOR));
        let mut afar: Vec<String> = colors.map(|colors| format!("{colors:?}")).collect();
        afar.sort();
        last = (formats, afar);
        let is_cooked = !last.0.is_empty() && (last.0.iter()).all(|format| format.is_compressed());
        if is_cooked && !last.1.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    (scene, last.0, last.1)
}

#[test]
fn a_packed_game_is_the_same_without_its_project() {
    let dir = tempfile::tempdir().unwrap();
    let (project, packed) = (dir.path().join("project"), dir.path().join("packed"));
    fs::create_dir_all(&project).unwrap();
    let paint = |name: &str, color: [u8; 3]| {
        let mut png = std::io::Cursor::new(Vec::new());
        let picture = RgbImage::from_pixel(8, 8, Rgb(color));
        picture.write_to(&mut png, ImageFormat::Png).unwrap();
        put(&project, name, png.get_ref());
        png.into_inner()
    };
    let bark = paint("bark.png", [200, 90, 30]);
    paint("brick.png", [10, 200, 90]);
    let crate_ = glb(
        json!([{"name": "Crate", "mesh": 0, "translation": [0, 4, 0], "extras": {"locus": {"RigidBody": "Dynamic", "Solid": "AsSeen"}}}]),
        json!({
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"uri": "bark.png"}],
        }),
    );
    put(&project, "crate.glb", &crate_);
    let brick = json!({"pictures": {"color": "brick.png"}});
    put(
        &project,
        "materials/brick.material.json",
        brick.to_string().as_bytes(),
    );
    fs::create_dir_all(project.join("scripts")).unwrap();
    // It takes a module and data from another directory along.
    let script = "import { type Id, setVelocity } from \"locus\";\nimport { way } from \"../data/way.ts\";\nexport function tick(mine: Id[]) { for (const id of mine) setVelocity(id, way()); }";
    fs::write(project.join("scripts/go.ts"), script).unwrap();
    let way = "import pace from \"./pace.json\";\nexport const way = (): [number, number, number] => [pace.speed, 0, 0];";
    fs::create_dir_all(project.join("data")).unwrap();
    fs::write(project.join("data/way.ts"), way).unwrap();
    fs::write(project.join("data/pace.json"), r#"{"speed": 1}"#).unwrap();

    let mut engine = open(&project);
    engine.call(json!({"do": "new_scene"}));
    engine.spawn(json!({"Camera3d": {}}));
    engine.spawn(json!({"Shape": {"Plane": {"size": [20, 20]}}, "Solid": "AsSeen", "Material": {"file": "materials/brick.material.json"}}));
    engine.spawn(json!({"Name": "Crate", "Model": "crate.glb"}));
    engine.spawn(json!({"Shape": {"Sphere": {"radius": 1}}, "RigidBody": "Dynamic", "Solid": "AsSeen", "Script": {"file": "scripts/go.ts"}, "Transform": {"translation": [0, 3, 6]}}));
    let cells = engine.spawn(json!({"Cells": {"size": 50, "reach": 60}}));
    let far = json!({"do": "spawn", "parent": cells, "components": {"Name": "Far", "Model": "crate.glb", "Transform": {"translation": [200, 0, 0]}}});
    engine.call(far);
    engine.call(json!({"do": "save", "path": project.join("scenes/main.bsn")}));

    let target = &TARGETS[0];
    let world = engine.0.world();
    let mut told = Vec::new();
    cook(world, &project, target, &mut |report| told.push(report)).unwrap();
    assert!(
        !told.is_empty() && !told.iter().any(pack::is_failure),
        "{told:?}"
    );
    let missing = Game {
        scene: "scenes/other.bsn".into(),
        ..game()
    };
    let system = "x86_64-unknown-linux-gnu";
    let refused = pack(&project, &missing, target, system, &packed).unwrap_err();
    assert!(refused.contains("scenes/other.bsn"), "{refused}");
    pack(&project, &game(), target, system, &packed).unwrap();
    drop(engine);

    let original = play(&project);
    fs::remove_dir_all(&project).unwrap();
    assert_ne!(fs::read(packed.join("assets/bark.png")).ok(), Some(bark));
    let copy = play(&packed);
    assert_eq!(original.0, copy.0);
    assert_eq!(original.1, copy.1, "the textures");
    assert!(copy.1.iter().all(|format| format.is_compressed()) && !copy.1.is_empty());
    assert_eq!(original.2, copy.2, "what is seen far away");
    assert!(!copy.2.is_empty());
}
