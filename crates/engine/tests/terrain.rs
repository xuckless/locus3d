//! The ground of a terrain is where its file says, for lines, for bodies, and after undo; and what sculpting and scattering
//! make of it.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;
use std::path::Path;

use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureViewDimension};
use common::{Engine, command};
use locus_cook::Format;
use locus_engine::Screen;
use locus_engine::edit::Gesture;
use locus_engine::script::Project;
use locus_engine::terrain::cook_all;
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
        json!({"Terrain": {"height": 10, "depth": 11}}),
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

fn height(engine: &mut Engine, x: f32, z: f32) -> f32 {
    100.0 - down(engine, x, z).expect("ground").distance
}

/// With a radius of 10 m.
fn sculpt(id: Id, brush: Value, along: Value, strength: f32) -> Value {
    json!({"do": "sculpt", "id": id, "brush": brush, "along": along, "radius": 10, "strength": strength})
}

#[test]
fn a_brush_changes_the_ground_and_only_save_the_file() {
    let (mut engine, project) = engine();
    let file = project.path().join("assets/step.r16");
    let scene = project.path().join("hills.bsn");
    let id = engine.spawn(terrain("step.r16", 40.0));
    let first = fs::read(&file).unwrap();
    engine.call(json!({"do": "save", "path": scene}));
    assert_eq!(fs::read(&file).unwrap(), first, "nothing was sculpted");

    // Back of the step it is 0 high, and in front 40. A line of 20 m, then a place at its side.
    engine.call(sculpt(
        id,
        json!("raise"),
        json!([[-10, 0, -32], [10, 7, -32]]),
        6.0,
    ));
    let places = [
        (-10.0, -32.0, 6.0),
        (0.0, -32.0, 6.0),
        (10.0, -32.0, 6.0),
        // Half way to the rim.
        (0.0, -27.0, 3.0),
        (0.0, -22.0, 0.0),
        (-20.0, -32.0, 0.0),
        (0.0, 32.0, 40.0),
    ];
    let check = |engine: &mut Engine, times: f32| {
        for (x, z, expected) in places {
            let expected = if z > 0.0 { expected } else { expected * times };
            // The ground between two heights is straight, and the brush is round.
            let far = (height(engine, x, z) - expected).abs();
            assert!(far < 0.3, "{x} {z}: {far} from {expected}");
        }
    };
    check(&mut engine, 1.0);
    assert!(engine.status().unsaved);
    engine.call(json!({"do": "undo"}));
    check(&mut engine, 0.0);
    assert!(!engine.status().unsaved);
    engine.call(json!({"do": "redo"}));
    check(&mut engine, 1.0);
    assert_eq!(fs::read(&file).unwrap(), first, "not saved yet");

    engine.call(json!({"do": "save"}));
    let saved: Vec<u16> = (fs::read(&file).unwrap().as_chunks::<2>().0.iter())
        .map(|bytes| u16::from_le_bytes(*bytes))
        .collect();
    // The middle column, 32 m to the back: 16 rows from the middle.
    let share = f32::from(saved[16 * usize::from(SIDE) + 32]) / f32::from(u16::MAX);
    near(share * 40.0, 6.0, "in the file");
    let ground = |engine: &mut Engine| -> Vec<f32> {
        (-60..60).map(|x| height(engine, x as f32, -30.3)).collect()
    };
    let before = ground(&mut engine);
    engine.call(json!({"do": "open", "path": scene}));
    assert_eq!(ground(&mut engine), before, "as the file has it");

    // What is not saved goes with the scene.
    engine.call(sculpt(id, json!("lower"), json!([[0, 0, -32]]), 50.0));
    near(
        height(&mut engine, 0.0, -32.0),
        0.0,
        "no lower than the lowest",
    );
    engine.call(json!({"do": "open", "path": scene}));
    assert_eq!(ground(&mut engine), before, "the file is as it was");
}

#[test]
fn a_stroke_of_many_passes_is_undone_at_once() {
    let (mut engine, _project) = engine();
    let id = engine.spawn(terrain("step.r16", 40.0));
    let gesture = Some(Gesture {
        client: 1,
        number: 1,
    });
    for x in 0..8 {
        let pass = sculpt(id, json!("raise"), json!([[x * 8 - 32, 0, -32]]), 2.0);
        engine
            .ask_in(gesture, vec![command(pass)])
            .remove(0)
            .unwrap();
    }
    let high = height(&mut engine, 0.0, -32.0);
    assert!(high > 2.0, "they add up: {high}");
    engine.call(json!({"do": "undo"}));
    for x in -40..40 {
        near(height(&mut engine, x as f32, -32.0), 0.0, "all of it");
    }
    engine.call(json!({"do": "redo"}));
    near(height(&mut engine, 0.0, -32.0), high, "done again");
}

#[test]
fn flatten_and_smooth_level_the_ground() {
    let (mut engine, _project) = engine();
    let id = engine.spawn(terrain("slope.png", 32.0));
    engine.call(sculpt(
        id,
        json!({"flatten": {"height": 5}}),
        json!([[20, 0, 0]]),
        1.0,
    ));
    near(
        height(&mut engine, 20.0, 0.0),
        5.0,
        "at the height that was said",
    );
    let there = height(&mut engine, -20.0, 0.0);
    engine.call(sculpt(
        id,
        json!({"flatten": {}}),
        json!([[-20, 0, 0], [-10, 0, 0]]),
        1.0,
    ));
    near(
        height(&mut engine, -10.0, 0.0),
        there,
        "at that of the first place",
    );

    engine.call(json!({"do": "insert", "id": id, "components": terrain("step.r16", 40.0)}));
    // The step is between z = 0 and 2.
    let jump = |engine: &mut Engine| height(engine, 0.0, 2.0) - height(engine, 0.0, 0.0);
    let steep = jump(&mut engine);
    engine.call(sculpt(id, json!("smooth"), json!([[0, 0, 0]]), 1.0));
    let smooth = jump(&mut engine);
    assert!(
        smooth < steep / 2.0 && smooth > 0.0,
        "{steep}, then {smooth}"
    );
}

#[test]
fn a_terrain_without_pictures_gets_them_when_it_is_sculpted() {
    let (mut engine, project) = engine();
    let scene = project.path().join("new.bsn");
    let mut plain = terrain("", 40.0);
    plain["Terrain"]["surfaces"] = json!([{}, {}]);
    let id = engine.spawn(plain);
    let names = |engine: &mut Engine| {
        let terrain = engine.get(id).components["Terrain"].clone();
        (terrain["heights"].clone(), terrain["weights"].clone())
    };
    engine.call(sculpt(id, json!("raise"), json!([[0, 0, 0]]), 4.0));
    near(height(&mut engine, 0.0, 0.0), 4.0, "raised");
    near(height(&mut engine, 40.0, 0.0), 0.0, "where it was put");
    engine.call(sculpt(id, json!("lower"), json!([[40, 0, 0]]), 25.0));
    near(height(&mut engine, 40.0, 0.0), -10.0, "a quarter down");
    engine.call(json!({"do": "undo"}));
    assert_eq!(
        names(&mut engine),
        (json!("terrain/heights.png"), json!(""))
    );
    engine.call(sculpt(
        id,
        json!({"paint": {"surface": 1}}),
        json!([[0, 0, 0]]),
        1.0,
    ));
    engine.call(json!({"do": "undo"}));
    engine.call(json!({"do": "undo"}));
    assert_eq!(names(&mut engine), (json!(""), json!("")));
    near(height(&mut engine, 0.0, 0.0), 0.0, "flat again");
    engine.call(json!({"do": "save", "path": scene}));
    let directory = project.path().join("assets/terrain");
    assert!(!directory.exists(), "nothing names them");

    engine.call(json!({"do": "redo"}));
    engine.call(json!({"do": "redo"}));
    near(height(&mut engine, 0.0, 0.0), 4.0, "raised again");
    engine.call(json!({"do": "save"}));
    let weights = image::open(directory.join("weights.png"))
        .unwrap()
        .into_rgba8();
    let (middle, corner) = (weights.width() / 2, 0);
    let [first, second, ..] = weights.get_pixel(middle, middle).0;
    assert!(second > 230 && first < 25, "{first} {second}");
    assert_eq!(weights.get_pixel(corner, corner).0, [255, 0, 0, 0]);
    engine.call(json!({"do": "open", "path": scene}));
    near(height(&mut engine, 0.0, 0.0), 4.0, "from the file");
}

#[test]
fn what_no_brush_can_do_is_refused_and_changes_nothing() {
    let (mut engine, _project) = engine();
    let id = engine.spawn(terrain("slope.png", 32.0));
    let box_ = engine.spawn(json!({"Shape": {}}));
    let here = json!([[0, 0, 0]]);
    let before = height(&mut engine, 0.0, 0.0);
    let revision = engine.status().revision;
    let mut wide = sculpt(id, json!("raise"), here.clone(), 1.0);
    wide["radius"] = json!(0);
    let rows = [
        sculpt(box_, json!("raise"), here.clone(), 1.0),
        sculpt(Id(99), json!("raise"), here.clone(), 1.0),
        sculpt(id, json!("raise"), json!([]), 1.0),
        sculpt(id, json!("smooth"), here.clone(), 1.5),
        sculpt(id, json!({"paint": {"surface": 1}}), here.clone(), 1.0),
        json!({"do": "batch", "edits": [sculpt(id, json!("raise"), here, 1.0)]}),
        wide,
    ];
    for row in rows {
        engine.refused(row);
    }
    assert_eq!(engine.status().revision, revision);
    near(height(&mut engine, 0.0, 0.0), before, "as it was");
}

#[test]
fn a_file_that_another_program_changes_shows_by_itself() {
    let (mut engine, project) = engine();
    let id = engine.spawn(terrain("step.r16", 40.0));
    near(height(&mut engine, 0.0, -32.0), 0.0, "at first");
    engine.call(sculpt(id, json!("raise"), json!([[0, 0, -32]]), 5.0));
    // Of another length, for file systems whose times are coarse.
    let heights = vec![u8::MAX; 129 * 129 * 2];
    fs::write(project.path().join("assets/step.r16"), heights).unwrap();
    engine.0.update();
    near(height(&mut engine, 0.0, -32.0), 40.0, "the new file");
    engine.call(json!({"do": "undo"}));
    near(
        height(&mut engine, 0.0, -32.0),
        40.0,
        "the stroke was on another",
    );
}

/// The places of the bodies that are of no entity: the copies of a solid model.
fn copies(engine: &mut Engine) -> Vec<Vec3> {
    // Until they are there.
    engine.call(json!({"do": "look", "from": {"eye": [0, 9, 0], "at": [0, 0, 9]}}));
    let world = engine.0.world_mut();
    let mut bodies = world.query_filtered::<&Transform, (
        With<avian3d::prelude::Collider>,
        Without<locus_engine::shape::Solid>,
    )>();
    let mut places: Vec<Vec3> = bodies.iter(world).map(|copy| copy.translation).collect();
    places.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.z.total_cmp(&b.z)));
    places
}

#[test]
fn copies_stand_where_they_may_and_go_with_the_ground() {
    let (mut engine, project) = engine();
    let stone = json!([{"name": "Stone", "mesh": 0}]);
    model::put(project.path(), "stone.glb", &model::glb(stone, json!({})));
    let ground = engine.spawn(terrain("step.r16", 40.0));
    let scatter = |seed: u32| {
        json!({"Model": "stone.glb", "Solid": "AsSeen",
            "Scatter": {"density": 400, "seed": seed, "height": [0, 30], "slope": [0, 20]}})
    };
    let spawn = json!({"do": "spawn", "parent": ground, "components": scatter(1)});
    let Reply::Spawned(stones) = engine.call(spawn) else {
        panic!("a spawn answers with an id");
    };
    let first = copies(&mut engine);
    // 128 by 128 m have 655 cells of 5 m, and half of the ground is high.
    assert!((280..350).contains(&first.len()), "{}", first.len());
    assert!(first.iter().all(|at| at.y == 0.0 && at.z <= 0.0));
    let hit = down(&mut engine, first[9].x, first[9].z).expect("a stone");
    assert_eq!(hit.id, stones, "a copy is of the entity that scatters");
    assert!(hit.distance < 99.9);

    engine.call(json!({"do": "insert", "id": stones, "components": scatter(2)}));
    assert_ne!(copies(&mut engine), first, "another seed");
    engine.call(json!({"do": "undo"}));
    assert_eq!(copies(&mut engine), first, "the same seed");

    engine.call(sculpt(
        ground,
        json!("raise"),
        json!([[-30, 0, -40], [30, 0, -40]]),
        3.0,
    ));
    let raised = copies(&mut engine);
    assert!(raised.iter().any(|at| at.y > 2.0), "they are lifted");
    // The game makes all of them anew.
    engine.enter(Mode::Paused);
    engine.call(json!({"do": "step", "ticks": 1}));
    assert_eq!(copies(&mut engine), raised);
    engine.call(json!({"do": "stop"}));
    engine.call(json!({"do": "undo"}));
    assert_eq!(copies(&mut engine), first, "back with the ground");

    engine.call(json!({"do": "remove", "id": stones, "components": ["Solid"]}));
    assert_eq!(copies(&mut engine), []);
    let hit = down(&mut engine, first[9].x, first[9].z).expect("a stone");
    assert_eq!(hit.id, stones, "seen, but not solid");
    engine.call(json!({"do": "remove", "id": stones, "components": ["Scatter"]}));
    let hit = down(&mut engine, first[9].x, first[9].z).expect("ground");
    assert_eq!(hit.id, ground);
    let itself = down(&mut engine, 0.0, 0.0).expect("the stone");
    assert_ne!(itself.id, ground);
}

/// The first texels of the pictures that hold all surfaces of a terrain: of the colours, whose fourth part is the roughness,
/// and of the normals, whose fourth is the occlusion.
fn made(engine: &mut Engine, format: TextureFormat) -> Vec<[u8; 4]> {
    down(engine, 0.0, 0.0).expect("ground");
    // Bevy takes away what nothing uses once a frame.
    engine.0.update();
    let images = engine.0.world().resource::<Assets<Image>>();
    let arrays = images.iter().filter(|(_, image)| {
        let view = image.texture_view_descriptor.as_ref();
        view.and_then(|view| view.dimension) == Some(TextureViewDimension::D2Array)
            && image.texture_descriptor.format == format
    });
    let first = |image: &Image| image.data.as_ref().unwrap()[..4].try_into().unwrap();
    arrays.map(|(_, image)| first(image)).collect()
}

#[test]
fn a_surface_is_made_of_a_material_file_as_walls_are() {
    let (mut engine, project) = engine();
    let assets = project.path().join("assets");
    let picture = |file: &str, color: [u8; 4]| {
        let picture = image::RgbaImage::from_pixel(4, 4, image::Rgba(color));
        picture.save(assets.join(file)).unwrap();
    };
    picture("moss.png", [10, 90, 20, 255]);
    picture("bumps.png", [218, 100, 218, 255]);
    picture("packed.png", [77, 180, 0, 255]);
    let file = assets.join("moss.material.json");
    let good = r#"{"pictures": {"color": "moss.png", "normal": "bumps.png", "packed": "packed.png"}, "directx": true}"#;
    fs::write(&file, good).unwrap();
    let mut ground = terrain("slope.png", 32.0);
    ground["Terrain"]["surfaces"] = json!([{"material": "moss.material.json"}, {"tile": 2}]);
    let id = engine.spawn(ground.clone());
    let (colors, normals) = (TextureFormat::Rgba8UnormSrgb, TextureFormat::Rgba8Unorm);
    assert_eq!(made(&mut engine, colors), [[10, 90, 20, 180]]);
    assert_eq!(
        made(&mut engine, normals),
        [[218, 155, 218, 77]],
        "green is turned up"
    );
    let Reply::Materials(all) = engine.call(json!({"do": "materials"})) else {
        panic!("a list of materials");
    };
    assert_eq!(
        (all.files.len(), &all.files[0].entities[..]),
        (1, &[id][..])
    );

    picture("moss.png", [200, 90, 20, 255]);
    fs::write(&file, good.replace("true", "false")).unwrap();
    engine.0.update();
    assert!(made(&mut engine, colors).contains(&[200, 90, 20, 180]));
    let now = made(&mut engine, normals);
    assert!(now.contains(&[218, 100, 218, 77]), "{now:?}");
    fs::write(&file, "{").unwrap();
    engine.0.update();
    assert_eq!(
        made(&mut engine, normals).len(),
        now.len(),
        "a broken one changes nothing"
    );
    assert!(
        engine
            .refused(json!({"do": "spawn", "components": ground}))
            .to_string()
            .contains("moss.material.json:1")
    );
    for (file, reason) in [
        ("../moss.material.json", "inside the project"),
        ("mos.material.json", "close to it"),
    ] {
        ground["Terrain"]["surfaces"][0]["material"] = json!(file);
        let error = engine
            .refused(json!({"do": "spawn", "components": ground}))
            .to_string();
        assert!(error.contains(reason), "{file}: {error}");
    }
}

#[test]
fn copies_grow_where_their_surface_is_painted() {
    let (mut engine, project) = engine();
    let stone = json!([{"name": "Stone", "mesh": 0}]);
    model::put(project.path(), "stone.glb", &model::glb(stone, json!({})));
    let mut ground = terrain("", 40.0);
    ground["Terrain"]["surfaces"] = json!([{}, {}]);
    let ground = engine.spawn(ground);
    let mut sow = |surface: Value| {
        let of = json!({"density": 400, "scale": [0.1, 0.1], "surface": surface});
        let stones = json!({"Model": "stone.glb", "Solid": "AsSeen", "Scatter": of});
        engine.call(json!({"do": "spawn", "parent": ground, "components": stones}));
        let copies = copies(&mut engine);
        engine.call(json!({"do": "undo"}));
        copies
    };
    let everywhere = sow(json!(null));
    assert_eq!(sow(json!(0)), everywhere, "all is the first");
    assert_eq!(sow(json!(1)), []);
    assert_eq!(sow(json!(7)), [], "there is none");

    let of = json!({"density": 400, "scale": [0.1, 0.1], "surface": 1});
    let stones = json!({"Model": "stone.glb", "Solid": "AsSeen", "Scatter": of});
    engine.call(json!({"do": "spawn", "parent": ground, "components": stones}));
    let way = json!([[-40, 0, -30], [40, 0, -30]]);
    engine.call(sculpt(
        ground,
        json!({"paint": {"surface": 1}}),
        way.clone(),
        1.0,
    ));
    let first = copies(&mut engine);
    let near = |at: &&Vec3| (at.z + 30.0).abs() < 10.0 && at.x.abs() < 50.0;
    assert!(
        first.len() > 20 && first.iter().all(|at| near(&at)),
        "{first:?}"
    );
    assert!(
        first.iter().all(|at| everywhere.contains(at)),
        "none is elsewhere for it"
    );
    let there = everywhere.iter().filter(near).count();
    assert!(first.len() < there, "at the rim there are fewer");
    // More of it, on ground that is shown already.
    engine.call(sculpt(ground, json!({"paint": {"surface": 1}}), way, 1.0));
    let more = copies(&mut engine);
    assert!(more.len() > first.len() && first.iter().all(|at| more.contains(at)));
    engine.call(json!({"do": "undo"}));
    assert_eq!(copies(&mut engine), first);
    engine.enter(Mode::Paused);
    engine.call(json!({"do": "step", "ticks": 1}));
    assert_eq!(copies(&mut engine), first, "the game makes them anew");
}

#[test]
fn a_land_of_tiles_is_the_same_ground_and_is_sculpted_as_one() {
    let (mut engine, project) = engine();
    let scene = project.path().join("land.bsn");
    let hill = |x: u16, z: u16| {
        let at = |at: u16| (f32::from(at) / 11.0).sin() * 0.5 + 0.5;
        (at(x) * at(z) * 65535.0) as u16
    };
    write(project.path(), "hill.png", hill);
    let red = |x: u32, z: u32| {
        if x > z {
            [0, 255, 0, 0]
        } else {
            [255, 0, 0, 0]
        }
    };
    let weights = image::RgbaImage::from_fn(128, 128, |x, z| image::Rgba(red(x, z)));
    weights.save(project.path().join("assets/w.png")).unwrap();
    let mut whole = terrain("hill.png", 40.0);
    whole["Terrain"]["weights"] = json!("w.png");
    whole["Terrain"]["surfaces"] = json!([{}, {}]);
    whole["Transform"] = json!({"translation": [300, 0, 0]});
    let ground = engine.spawn(whole);
    let stone = json!([{"name": "Stone", "mesh": 0}]);
    model::put(project.path(), "stone.glb", &model::glb(stone, json!({})));
    let below = |engine: &mut Engine, components: Value| {
        engine.call(json!({"do": "spawn", "parent": ground, "components": components}))
    };
    below(
        &mut engine,
        json!({"Model": "stone.glb", "Scatter": {"density": 400, "scale": [0.01, 0.01]}}),
    );
    below(
        &mut engine,
        json!({"Name": "House", "Transform": {"translation": [40, 3, -40]}}),
    );
    engine.call(json!({"do": "look", "from": {"eye": [300, 90, 0], "at": [300, 0, 9]}}));
    let ground_at = |engine: &mut Engine| -> Vec<f32> {
        let along = (-10..11).map(|at| at as f32 * 6.17);
        let places = along
            .clone()
            .flat_map(|x| along.clone().map(move |z| (x, z)));
        places.map(|(x, z)| height(engine, 300.0 + x, z)).collect()
    };
    let before = (ground_at(&mut engine), engine.get(ground));

    for across in [0, 1, 3, 65] {
        engine.refused(json!({"do": "split_terrain", "id": ground, "across": across}));
    }
    let Reply::Spawned(cells) =
        engine.call(json!({"do": "split_terrain", "id": ground, "across": 4}))
    else {
        panic!("the cells");
    };
    // Steps of half a metre lie on the old ones: the ground is the same but for how a square is halved.
    let far = |a: &[f32], b: &[f32]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max)
    };
    assert!(far(&ground_at(&mut engine), &before.0) < 0.35);
    let named = |engine: &mut Engine, name: &str| {
        let found = json!({"do": "query", "with": ["Name"]});
        let Reply::Entities(all) = engine.call(found) else {
            panic!("entities");
        };
        let found = all
            .into_iter()
            .find(|entity| entity.name.as_deref() == Some(name));
        found.unwrap_or_else(|| panic!("no {name}"))
    };
    let count = |engine: &mut Engine, with: &str| match engine
        .call(json!({"do": "query", "with": [with]}))
    {
        Reply::Entities(all) => all.len(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        (count(&mut engine, "Terrain"), count(&mut engine, "Scatter")),
        (16, 16)
    );
    let world = engine.0.world_mut();
    let mut names = world.query::<(&Name, &GlobalTransform)>();
    let mut houses = names
        .iter(world)
        .filter(|(name, _)| name.as_str() == "House");
    let at = houses.next().unwrap().1.translation();
    assert_eq!(at, vec3(340.0, 3.0, -40.0));

    // One stroke over the corner of four tiles, that begins on one of them.
    let tile = named(&mut engine, "Land 0 0").id;
    let stroke = |brush: Value, strength: f32| sculpt(tile, brush, json!([[332, 0, 32]]), strength);
    let calm = ground_at(&mut engine);
    engine.call(stroke(json!("raise"), 6.0));
    let near_corner = |engine: &mut Engine, away: f32| {
        [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
            .map(|(x, z)| height(engine, 332.0 + x * away, 32.0 + z * away))
    };
    let raised = near_corner(&mut engine, 0.01);
    assert!(
        raised.iter().all(|high| (high - raised[0]).abs() < 0.05),
        "{raised:?}"
    );
    let was = calm[15 * 21 + 15];
    assert!(raised[0] > was + 3.0, "{raised:?}, not {was}");
    engine.call(stroke(json!("smooth"), 1.0));
    engine.call(stroke(json!({"paint": {"surface": 1}}), 1.0));
    let sculpted = ground_at(&mut engine);
    for _ in 0..3 {
        engine.call(json!({"do": "undo"}));
    }
    assert_eq!(ground_at(&mut engine), calm, "each stroke is one step");
    for _ in 0..3 {
        engine.call(json!({"do": "redo"}));
    }
    assert_eq!(ground_at(&mut engine), sculpted);

    engine.call(json!({"do": "save", "path": scene}));
    let files = fs::read_dir(project.path().join("assets")).unwrap().count();
    // Heights and weights of 16 tiles, and slope, step, hill, w and the stone.
    assert_eq!(files, 37);
    let saved = ground_at(&mut engine);
    assert!(far(&saved, &sculpted) < 0.001);
    engine.call(json!({"do": "open", "path": scene}));
    engine.call(json!({"do": "look", "from": {"eye": [300, 90, 0], "at": [300, 0, 9]}}));
    assert_eq!(ground_at(&mut engine), saved, "as the files have it");

    assert!(engine.get(cells).components.contains_key("Cells"));
}

#[test]
fn a_split_is_taken_back_at_once() {
    let (mut engine, project) = engine();
    let ground = engine.spawn(terrain("slope.png", 32.0));
    let before = engine.get(ground);
    engine.call(json!({"do": "split_terrain", "id": ground, "across": 2}));
    engine.refused(json!({"do": "get", "id": ground}));
    let slope = height(&mut engine, 0.0, 0.0);
    near(slope, 16.0, "the middle of the slope");
    engine.call(json!({"do": "undo"}));
    assert_eq!(engine.get(ground), before);
    engine.call(json!({"do": "save", "path": project.path().join("s.bsn")}));
    let files = fs::read_dir(project.path().join("assets")).unwrap().count();
    assert_eq!(files, 2, "tiles that nothing names are not written");
    engine.call(json!({"do": "redo"}));
    engine.refused(json!({"do": "get", "id": ground}));
    near(height(&mut engine, 0.0, 0.0), 16.0, "again");
}

#[test]
fn the_ground_of_a_scene_is_cooked_for_a_target() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    for name in ["color", "rough"] {
        let picture = image::RgbImage::from_pixel(8, 8, image::Rgb([9, 99, 200]));
        picture
            .save(project.join(format!("assets/{name}.png")))
            .unwrap();
    }
    let material = json!({"pictures": {"color": "color.png", "roughness": "rough.png"}});
    fs::write(
        project.join("assets/moss.material.json"),
        material.to_string(),
    )
    .unwrap();
    let mut ground = terrain("slope.png", 32.0);
    ground["Terrain"]["surfaces"] = json!([{"material": "moss.material.json"}, {"tile": 2}]);
    engine.spawn(ground);
    engine.call(json!({"do": "save", "path": project.join("hill.bsn")}));
    let cook = || {
        let mut told = Vec::new();
        cook_all(engine.0.world(), project, Format::Astc, |report| {
            told.push(report)
        })
        .unwrap();
        let kitchen = locus_cook::kitchen(project, Format::Astc);
        let made = locus_cook::files(&kitchen, &["ktx2"]).unwrap();
        (told.len(), made.len())
    };
    // The colours with the roughness, and the normals with the occlusion, which come from the same picture.
    assert_eq!(cook(), (0, 2));
    fs::remove_file(project.join("assets/rough.png")).unwrap();
    assert_eq!(cook().0, 1, "it is told what is missing");
}

/// An engine that shows what a window would, with a stone two metres wide, and the eye over the middle.
fn seeing() -> (Engine, tempfile::TempDir) {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().to_path_buf();
    let mut engine = Engine::with(move |app| {
        app.insert_resource(Project(path))
            .insert_resource(Screen::Editor);
    });
    let stone = json!([{"name": "Stone", "mesh": 0}]);
    model::put(project.path(), "stone.glb", &model::glb(stone, json!({})));
    engine.call(json!({"do": "new_scene"}));
    (engine, project)
}

/// Where stones are seen, by themselves or among others, once that has not changed for a while.
fn seen_stones(engine: &mut Engine) -> Vec<Vec3> {
    let now = |engine: &mut Engine| {
        let world = engine.0.world_mut();
        let mut all = world.query::<(&Mesh3d, &GlobalTransform, &InheritedVisibility)>();
        let meshes = world.resource::<Assets<Mesh>>();
        let mut stones = Vec::new();
        for (mesh, place, _) in all.iter(world).filter(|(.., shown)| shown.get()) {
            let corners = meshes.get(mesh).and_then(|mesh| {
                let corners = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
                let indices = mesh.indices().map(|indices| indices.iter().collect());
                Some((
                    corners,
                    indices.unwrap_or_else(|| (0..corners.len()).collect()),
                ))
            });
            let Some((corners, indices)): Option<(_, Vec<usize>)> = corners else {
                continue;
            };
            // The 12 triangles of a stone follow each other, and come after the ground.
            let place = |corner: &usize| place.transform_point(corners[*corner].into());
            stones.extend(indices.rchunks(36).filter_map(|stone| {
                let corners: Vec<Vec3> = stone.iter().map(place).collect();
                let low = corners.iter().copied().reduce(Vec3::min)?;
                let high = corners.iter().copied().reduce(Vec3::max)?;
                let is_stone = stone.len() == 36 && high.y - low.y > 1.9 && high.x - low.x < 4.0;
                is_stone.then(|| low.midpoint(high))
            }));
        }
        stones.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.z.total_cmp(&b.z)));
        stones
    };
    let mut known = (Vec::new(), 0);
    for _ in 0..5000 {
        engine.0.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
        let seen = now(engine);
        known = match seen == known.0 {
            true => (seen, known.1 + 1),
            false => (seen, 0),
        };
        if known.1 > 200 {
            break;
        }
    }
    known.0
}

#[track_caller]
fn same_places(seen: &[Vec3], right: &[Vec3]) {
    assert_eq!(seen.len(), right.len());
    for place in right {
        let found = seen.iter().any(|other| other.distance(*place) < 0.05);
        assert!(found, "none is seen at {place}");
    }
}

#[test]
fn copies_far_away_are_one_mesh_and_stand_where_they_did() {
    let (mut engine, _project) = seeing();
    let land = json!({"Terrain": {"size": [512, 512], "height": 40, "depth": 10}});
    let ground = engine.spawn(land);
    let drawn = |engine: &mut Engine| {
        let world = engine.0.world_mut();
        world
            .query::<(&Mesh3d, &InheritedVisibility)>()
            .iter(world)
            .count()
    };
    copies(&mut engine);
    let of_ground = drawn(&mut engine);
    let stones = json!({"Model": "stone.glb", "Solid": "AsSeen", "Scatter": {"density": 400, "scale": [1, 1]}});
    engine.call(json!({"do": "spawn", "parent": ground, "components": stones}));
    let all = copies(&mut engine);
    assert!(all.len() > 9000, "{}", all.len());
    same_places(&seen_stones(&mut engine), &all);
    let from_here = drawn(&mut engine) - of_ground;
    assert!(from_here < all.len() / 8, "{from_here}");

    // Those far away go with their ground too, and what is hit is the stone.
    let way = json!([[200, 0, 200], [220, 0, 200]]);
    engine.call(sculpt(ground, json!("raise"), way, 5.0));
    let raised = copies(&mut engine);
    assert_ne!(raised, all);
    same_places(&seen_stones(&mut engine), &raised);
    let high = raised.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    let hit = down(&mut engine, high.x, high.z).expect("a stone");
    near(hit.distance, 99.0 - high.y, "its top");
}

#[test]
fn copies_of_a_cell_that_is_away_stand_where_they_will() {
    let (mut engine, _project) = seeing();
    let land = json!({"Transform": {"translation": [1000, 0, 0]},
        "Terrain": {"size": [512, 512], "height": 40, "depth": 10}});
    let ground = engine.spawn(land);
    let stones = json!({"Model": "stone.glb", "Solid": "AsSeen", "Scatter": {"density": 100, "scale": [1, 1]}});
    engine.call(json!({"do": "spawn", "parent": ground, "components": stones}));
    engine.call(json!({"do": "split_terrain", "id": ground, "across": 2}));
    let bodies = |engine: &mut Engine| {
        let world = engine.0.world_mut();
        let mut bodies = world.query_filtered::<&GlobalTransform, (
            With<avian3d::prelude::Collider>,
            Without<locus_engine::shape::Solid>,
        )>();
        let places = bodies.iter(world).map(|copy| copy.translation());
        places.collect::<Vec<Vec3>>()
    };
    let afar = seen_stones(&mut engine);
    assert_eq!(bodies(&mut engine), [], "none of them is there");
    engine.call(json!({"do": "look", "from": {"eye": [1000, 9, 0], "at": [1000, 0, 9]}}));
    let near = bodies(&mut engine);
    assert!(near.len() > 2000, "{}", near.len());
    same_places(&afar, &near);
}
