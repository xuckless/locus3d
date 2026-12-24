//! The ground of a terrain is where its file says, for lines, for bodies, and after undo.

mod common;

use std::fs;
use std::path::Path;

use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{Hit, Id, Mode, Reply};
use serde_json::{Value, json};

const SIDE: u16 = 65;

/// Writes heights to the project, a number for each column and row.
fn write(project: &Path, name: &str, height: impl Fn(u16, u16) -> u16) {
    let rows = (0..SIDE).flat_map(|z| (0..SIDE).map(move |x| (x, z)));
    let heights: Vec<u16> = rows.map(|(x, z)| height(x, z)).collect();
    let path = project.join("assets").join(name);
    match name.ends_with(".png") {
        true => {
            let side = u32::from(SIDE);
            let picture = image::ImageBuffer::<image::Luma<u16>, _>::from_raw(side, side, heights);
            picture
                .expect("as many as it has pixels")
                .save(path)
                .unwrap();
        }
        false => fs::write(
            path,
            heights
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
        .unwrap(),
    }
}

/// An engine in a project with these files: a slope that rises along X from 0 to 32 m over 128 m, and a step of 16 m that is
/// high at the front.
fn engine() -> (Engine, tempfile::TempDir) {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join("assets")).unwrap();
    write(project.path(), "slope.png", |x, _| x * 1023);
    write(project.path(), "step.r16", |_, z| {
        if z > 32 { u16::MAX } else { 0 }
    });
    let path = project.path().to_path_buf();
    let engine = Engine::with(move |app| {
        app.insert_resource(Project(path));
    });
    (engine, project)
}

fn terrain(heights: &str, height: f32) -> Value {
    json!({"Terrain": {"heights": heights, "size": [128, 128], "height": height}, "Solid": "AsSeen", "RigidBody": "Static"})
}

fn down(engine: &mut Engine, x: f32, z: f32) -> Option<Hit> {
    match engine.call(json!({"do": "cast", "from": [x, 100, z], "direction": [0, -1, 0]})) {
        Reply::Hit(hit) => hit,
        other => panic!("{other:?}"),
    }
}

fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < 0.02, "{what}: {a}, not {b}");
}

#[test]
fn lines_meet_the_ground_where_the_file_has_it() {
    let (mut engine, _project) = engine();
    // 1023 a column makes 65472 of 65535 at the last.
    let highest = 32.0 * 65472.0 / 65535.0;
    let id = engine.spawn(terrain("slope.png", 32.0));
    for (x, z) in [
        (-64.0, 0.0),
        (-20.3, 11.7),
        (0.0, 0.0),
        (0.7, 0.9),
        (63.0, -63.0),
    ] {
        let hit = down(&mut engine, x, z).expect("ground");
        assert_eq!(hit.id, id);
        near(100.0 - hit.distance, highest * (x + 64.0) / 128.0, "height");
        near(-hit.normal[0] / hit.normal[1], highest / 128.0, "slope");
    }
    assert_eq!(
        down(&mut engine, 64.5, 0.0).map(|hit| hit.id),
        None,
        "beside it"
    );

    engine.call(json!({"do": "insert", "id": id, "components": {"Transform": {"translation": [10, 5, 0], "scale": [2, 1, 1]}}}));
    let hit = down(&mut engine, 10.0, 3.0).expect("ground");
    near(
        100.0 - hit.distance,
        5.0 + highest / 2.0,
        "height of a moved one",
    );
    near(
        -hit.normal[0] / hit.normal[1],
        highest / 256.0,
        "slope of a wide one",
    );
}

#[test]
fn undo_brings_the_ground_back() {
    let (mut engine, _project) = engine();
    let id = engine.spawn(terrain("step.r16", 16.0));
    let high = |engine: &mut Engine| 100.0 - down(engine, 0.0, 32.0).expect("ground").distance;
    near(high(&mut engine), 16.0, "at first");
    engine.call(json!({"do": "insert", "id": id, "components": terrain("step.r16", 40.0)}));
    near(high(&mut engine), 40.0, "higher");
    engine.call(json!({"do": "undo"}));
    near(high(&mut engine), 16.0, "undone");
    engine.call(json!({"do": "remove", "id": id, "components": ["Terrain"]}));
    assert_eq!(down(&mut engine, 0.0, 32.0).map(|hit| hit.id), None);
}

#[test]
fn characters_stand_on_it() {
    let (mut engine, _project) = engine();
    engine.spawn(terrain("step.r16", 16.0));
    let mut who = |z: f32, y: f32| -> Id {
        engine.spawn(json!({"Character": {}, "Shape": {"Capsule": {"radius": 0.4, "length": 1}}, "Transform": {"translation": [3.3, y, z]}}))
    };
    let (above, below) = (who(20.0, 18.0), who(-20.0, 2.0));
    engine.enter(Mode::Paused);
    // The first tick waits for the ground, so that nobody falls through.
    engine.call(json!({"do": "step", "ticks": 120}));
    for (id, ground) in [(above, 16.0), (below, 0.0)] {
        let height = engine.get(id).components["Transform"]["translation"][1]
            .as_f64()
            .unwrap();
        // Half of the capsule, and the room it leaves.
        near(height as f32, ground + 0.91, "it stands");
    }
}

#[test]
fn what_no_terrain_can_be_is_refused() {
    let (mut engine, _project) = engine();
    let refused = [
        json!({"Terrain": {"size": [0, 10]}}),
        json!({"Terrain": {"surfaces": []}}),
        json!({"Terrain": {"surfaces": [{}, {}, {}, {}, {}]}}),
        json!({"Terrain": {"surfaces": [{"tile": 0}]}}),
        json!({"Terrain": {"heights": "../outside.png"}}),
    ];
    for components in refused {
        engine.refused(json!({"do": "spawn", "components": components}));
    }
    // A file may come later: it is not shown, and nothing waits for it.
    engine.spawn(terrain("none.png", 10.0));
    assert_eq!(down(&mut engine, 0.0, 0.0).map(|hit| hit.id), None);
}
