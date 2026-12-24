//! A world in cells: what is there, what comes back as it was, and that ids, signals, undo and files know no borders.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use bevy::prelude::*;
use common::Engine;
use locus_engine::Screen;
use locus_engine::script::Project;
use locus_protocol::{Cell, CommandError, Id, Mode, Reply};
use serde_json::{Value, json};
use tempfile::TempDir;

/// An engine with a world of cells of 50 m that are there up to 60 m from the camera, which is over the middle.
fn engine(dir: &TempDir) -> (Engine, Id, Id) {
    let mut engine = empty(dir);
    engine.call(json!({"do": "new_scene"}));
    let camera = engine.spawn(json!({"Camera3d": {}, "Transform": {"translation": [0, 5, 0]}}));
    let cells = engine.spawn(json!({"Cells": {"size": 50, "reach": 60}}));
    (engine, camera, cells)
}

fn empty(dir: &TempDir) -> Engine {
    let path = dir.path().to_path_buf();
    Engine::with(move |app| {
        app.insert_resource(Project(path));
    })
}

fn put(engine: &mut Engine, parent: Id, name: &str, x: f32, rest: Value) -> Id {
    let mut components = json!({"Name": name, "Transform": {"translation": [x, 0, 0]}});
    let rest = rest.as_object().unwrap().clone();
    components.as_object_mut().unwrap().extend(rest);
    let spawn = json!({"do": "spawn", "parent": parent, "components": components});
    match engine.call(spawn) {
        Reply::Spawned(id) => id,
        other => panic!("{other:?}"),
    }
}

fn list(engine: &mut Engine) -> Vec<Cell> {
    match engine.call(json!({"do": "cells"})) {
        Reply::Cells(cells) => cells,
        other => panic!("{other:?}"),
    }
}

/// The names of all that is there, but for the camera, the `Cells` and each cell.
fn there(engine: &mut Engine) -> Vec<String> {
    let query = json!({"do": "query", "with": ["Name"]});
    let Reply::Entities(all) = engine.call(query) else {
        panic!("entities");
    };
    let mut names: Vec<String> = all.into_iter().filter_map(|entity| entity.name).collect();
    names.sort();
    names
}

fn go(engine: &mut Engine, camera: Id, x: f32) {
    engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": x}));
    for _ in 0..20 {
        engine.0.update();
    }
    while engine
        .0
        .world_mut()
        .query::<&Name>()
        .iter(engine.0.world())
        .count()
        == usize::MAX
    {}
}

fn place(engine: &mut Engine, id: Id) -> (Option<Id>, Value) {
    let entity = engine.get(id);
    (
        entity.parent,
        entity.components["Transform"]["translation"].clone(),
    )
}

#[test]
fn what_is_near_is_there_and_the_rest_comes_back_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, camera, cells) = engine(&dir);
    let near = put(&mut engine, cells, "Near", 10.0, json!({}));
    let far = put(
        &mut engine,
        cells,
        "Far",
        210.0,
        json!({"Shape": {"Sphere": {"radius": 2}}}),
    );
    let all = list(&mut engine);
    assert_eq!(all.len(), 2);
    assert_eq!((all[1].x, all[1].z, all[1].entities), (4, 0, 1));
    assert_eq!(
        place(&mut engine, far),
        (Some(all[1].id), json!([10.0, 0.0, 0.0]))
    );
    assert_eq!(
        place(&mut engine, near),
        (Some(all[0].id), json!([10.0, 0.0, 0.0]))
    );
    engine.0.update();
    engine.0.update();
    assert_eq!(there(&mut engine), ["Near"]);

    // By its id it can be read and changed all the same.
    let was = engine.get(far);
    assert_eq!(was.components["Shape"]["Sphere"]["radius"], 2.0);
    engine
        .call(json!({"do": "set", "id": far, "component": "Shape", "path": "radius", "value": 3}));
    let changed = engine.get(far);
    assert_eq!(changed.components["Shape"]["Sphere"]["radius"], 3.0);
    go(&mut engine, camera, 200.0);
    assert_eq!(there(&mut engine), ["Far"]);
    assert_eq!(engine.get(far), changed);
    go(&mut engine, camera, 0.0);
    assert_eq!(there(&mut engine), ["Near"]);
    // Undone from here: the camera twice, then the radius.
    for _ in 0..3 {
        engine.call(json!({"do": "undo"}));
    }
    assert_eq!(engine.get(far), was);
    engine.call(json!({"do": "undo"}));
    assert_eq!(
        engine.refused(json!({"do": "get", "id": far})),
        CommandError::NoEntity(far)
    );
    assert_eq!(list(&mut engine).len(), 1, "its cell went with it");
    engine.call(json!({"do": "redo"}));
    assert_eq!(engine.get(far), was);
}

#[test]
fn what_leaves_its_cell_goes_to_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, _, cells) = engine(&dir);
    let stone = put(&mut engine, cells, "Stone", 0.0, json!({}));
    let first = place(&mut engine, stone).0.unwrap();
    let to = |x: f32| json!({"do": "set", "id": stone, "component": "Transform", "path": "translation.x", "value": x});
    engine.call(to(25.1));
    assert_eq!(
        place(&mut engine, stone).0,
        Some(first),
        "to and fro on the border"
    );
    engine.call(to(30.0));
    let (second, at) = place(&mut engine, stone);
    assert_ne!(second, Some(first));
    assert_eq!(at, json!([-20.0, 0.0, 0.0]));
    // Into a cell that is there, and into one that is away by now.
    engine.call(to(480.0));
    let (third, _) = place(&mut engine, stone);
    engine.0.update();
    engine.0.update();
    engine.call(json!({"do": "undo"}));
    assert_eq!(place(&mut engine, stone).0, second);
    engine.call(json!({"do": "redo"}));
    assert_eq!(place(&mut engine, stone).0, third);

    let refused = |engine: &mut Engine, command: Value, reason: &str| {
        let error = engine.refused(command).to_string();
        assert!(error.contains(reason), "{error}");
    };
    refused(
        &mut engine,
        json!({"do": "set", "id": first, "component": "Cell", "path": "x", "value": 9}),
        "made by the engine",
    );
    refused(
        &mut engine,
        json!({"do": "set", "id": cells, "component": "Cells", "path": "size", "value": 9}),
        "keeps its `size`",
    );
    refused(
        &mut engine,
        json!({"do": "insert", "id": cells, "components": {"Cells": {"size": 2}}}),
        "from 8 to",
    );
    engine.call(
        json!({"do": "set", "id": cells, "component": "Cells", "path": "reach", "value": 1000}),
    );
}

fn files(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = (fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    files.sort();
    files
}

#[test]
fn each_cell_has_its_file_and_only_what_changed_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, _, cells) = engine(&dir);
    let near = put(&mut engine, cells, "Near", 10.0, json!({}));
    let far = put(&mut engine, cells, "Far", 1010.0, json!({}));
    let child = put(&mut engine, far, "On it", 1.0, json!({}));
    let scene = dir.path().join("world.bsn");
    let files_of = dir.path().join("world.cells").join(cells.0.to_string());
    engine.call(json!({"do": "save", "path": scene}));
    assert_eq!(files(&files_of), ["0_0.bsn", "20_0.bsn"]);
    let text = fs::read_to_string(&scene).unwrap();
    assert!(!text.contains("Near") && text.contains("Cells"), "{text}");
    assert!(list(&mut engine).iter().all(|cell| !cell.unsaved));
    assert!(!engine.status().unsaved);
    let last = engine.get(far);

    let mut engine = empty(&dir);
    engine.call(json!({"do": "open", "path": scene}));
    assert_eq!(there(&mut engine), ["Near"]);
    assert_eq!(engine.get(far), last);
    assert_eq!(engine.get(child).parent, Some(far));
    let new = engine.spawn(json!({}));
    assert!(
        new > child,
        "ids of cells that were never read are taken: {new:?}"
    );
    engine.call(json!({"do": "undo"}));

    // Spoilt, so that a write would show.
    fs::write(files_of.join("20_0.bsn"), "not touched").unwrap();
    engine
        .call(json!({"do": "set", "id": near, "component": "Name", "path": "", "value": "Nearer"}));
    let unsaved: Vec<bool> = list(&mut engine).iter().map(|cell| cell.unsaved).collect();
    assert_eq!(unsaved, [true, false]);
    engine.call(json!({"do": "save"}));
    assert!(
        fs::read_to_string(files_of.join("0_0.bsn"))
            .unwrap()
            .contains("Nearer")
    );
    assert_eq!(
        fs::read_to_string(files_of.join("20_0.bsn")).unwrap(),
        "not touched"
    );
    // One that can't be read is left alone, and the rest goes on.
    engine.call(json!({"do": "look", "from": {"eye": [1000, 5, 0], "at": [1000, 0, 0]}}));
    for _ in 0..3 {
        engine.0.update();
    }
    assert_eq!(there(&mut engine), ["Nearer"]);

    // Emptied, it has no file; another file gets its own cells.
    engine.call(json!({"do": "despawn", "id": near}));
    let other = dir.path().join("other.bsn");
    engine.call(json!({"do": "save", "path": other}));
    let files_of_other = dir.path().join("other.cells").join(cells.0.to_string());
    assert_eq!(files(&files_of_other), ["20_0.bsn"]);
    assert_eq!(files(&files_of).len(), 2);
    engine.call(json!({"do": "undo"}));
    engine.call(json!({"do": "save"}));
    assert_eq!(files(&files_of_other).len(), 2);
    engine.call(json!({"do": "despawn", "id": near}));
    engine.call(json!({"do": "save"}));
    assert_eq!(files(&files_of_other), ["20_0.bsn"]);

    fs::copy(files_of.join("0_0.bsn"), files_of.join("20_0.bsn")).unwrap();
    let error = engine
        .refused(json!({"do": "open", "path": scene}))
        .to_string();
    assert!(
        error.contains("is in") && error.contains("20_0.bsn"),
        "{error}"
    );
}

#[test]
fn a_game_keeps_what_it_did_to_cells_until_it_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, camera, cells) = engine(&dir);
    let ground =
        json!({"Shape": {"Cuboid": {"size": [40, 1, 40]}}, "Solid": {}, "RigidBody": "Static"});
    let near = put(&mut engine, cells, "Near", 0.0, ground.clone());
    put(&mut engine, cells, "Far", 200.0, ground);
    // Thrown out of its cell, which is left behind.
    let ball = put(
        &mut engine,
        cells,
        "Ball",
        0.0,
        json!({"Shape": {"Sphere": {"radius": 1}}, "Solid": {}, "RigidBody": "Dynamic"}),
    );
    let before = (engine.get(near), engine.get(ball));
    let play = |engine: &mut Engine| {
        let set = |id: Id, x: f32| json!({"do": "set", "id": id, "component": "Transform", "path": "translation.x", "value": x});
        engine.enter(Mode::Paused);
        assert_eq!(there(engine), ["Ball", "Near"]);
        engine.call(json!({"do": "step", "ticks": 5}));
        engine.call(
            json!({"do": "set", "id": near, "component": "Name", "path": "", "value": "Seen"}),
        );
        engine.call(set(camera, 200.0));
        engine.call(json!({"do": "step", "ticks": 1}));
        assert_eq!(there(engine), ["Far"]);
        engine.call(set(ball, 200.0));
        engine.call(json!({"do": "step", "ticks": 30}));
        assert_eq!(there(engine), ["Ball", "Far"]);
        let fell = engine.get(ball);
        engine.call(set(camera, 0.0));
        engine.call(json!({"do": "step", "ticks": 1}));
        assert_eq!(there(engine), ["Seen"]);
        let left = engine.get(ball);
        engine.call(set(camera, 200.0));
        engine.call(json!({"do": "step", "ticks": 30}));
        let last = engine.get(ball);
        engine.call(json!({"do": "stop"}));
        (fell, left, last)
    };
    let first = play(&mut engine);
    assert_eq!(there(&mut engine), ["Ball", "Near"]);
    assert_eq!(
        (engine.get(near), engine.get(ball)),
        before,
        "as it was before"
    );
    assert_eq!(play(&mut engine), first, "the same again");
}

#[test]
fn a_signal_waits_for_who_is_away() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, camera, cells) = engine(&dir);
    fs::create_dir(dir.path().join("scripts")).unwrap();
    let door = r#"import { set, type Id } from "locus";
export function tick(mine: Id[]): void {}
export function open(self: Id, data: unknown): void {
  set(self, "Name", "Open to " + data);
}
"#;
    fs::write(dir.path().join("scripts/door.ts"), door).unwrap();
    let script = json!({"Script": {"file": "scripts/door.ts"}});
    let door = put(&mut engine, cells, "Door", 200.0, script);
    let lever = json!({"Connections": [{"signal": "pulled", "target": door, "function": "open"}]});
    let lever = engine.spawn(lever);
    engine.enter(Mode::Paused);
    engine.call(json!({"do": "step", "ticks": 1}));
    let Reply::Connections(all) = engine.call(json!({"do": "connections"})) else {
        panic!("connections");
    };
    assert_eq!(all[0].error, None);
    engine.call(json!({"do": "emit", "id": lever, "signal": "pulled", "data": "me"}));
    engine.call(json!({"do": "step", "ticks": 3}));
    assert_eq!(engine.get(door).name.unwrap(), "Door");
    engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": 200}));
    engine.call(json!({"do": "step", "ticks": 3}));
    assert_eq!(engine.get(door).name.unwrap(), "Open to me");
}

#[test]
fn a_script_remembers_a_cell_that_was_left() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, camera, cells) = engine(&dir);
    fs::create_dir(dir.path().join("scripts")).unwrap();
    let chest = r#"import { set, type Id } from "locus";
const opened = new Set<Id>();
export function tick(mine: Id[]): void {}
export function open(self: Id): void {
  set(self, "Name", opened.has(self) ? "Empty" : "Gold");
  opened.add(self);
}
"#;
    fs::write(dir.path().join("scripts/chest.ts"), chest).unwrap();
    let script = json!({"Script": {"file": "scripts/chest.ts"}});
    let chest = put(&mut engine, cells, "Chest", 0.0, script);
    let own = json!([{"signal": "opened", "target": chest, "function": "open"}]);
    engine.call(json!({"do": "insert", "id": chest, "components": {"Connections": own}}));
    let open = |engine: &mut Engine| {
        engine.call(json!({"do": "emit", "id": chest, "signal": "opened"}));
        engine.call(json!({"do": "step", "ticks": 2}));
        engine.get(chest).name.unwrap()
    };
    for _ in 0..2 {
        engine.enter(Mode::Paused);
        engine.call(json!({"do": "step", "ticks": 1}));
        assert_eq!(
            open(&mut engine),
            "Gold",
            "a new game knows nothing of the last"
        );
        for x in [200.0, 0.0] {
            engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": x}));
            engine.call(json!({"do": "step", "ticks": 30}));
            assert_eq!(there(&mut engine).is_empty(), x > 0.0);
        }
        assert_eq!(open(&mut engine), "Empty");
        engine.call(json!({"do": "stop"}));
    }
}

/// What is seen of the cells that are away: the lowest and highest corner of each mesh, and whether it is shown.
fn seen_afar(engine: &mut Engine) -> Vec<(Vec3, Vec3, bool)> {
    let world = engine.0.world_mut();
    let mut all = world.query::<(&Mesh3d, &GlobalTransform, &InheritedVisibility)>();
    let meshes = world.resource::<Assets<Mesh>>();
    let mut seen = Vec::new();
    for (mesh, place, shown) in all.iter(world) {
        let mesh = meshes.get(mesh).unwrap();
        // The scene's own have none.
        if mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_none() {
            continue;
        }
        let places = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
        let places = places.as_float3().unwrap().iter();
        let places = places.map(|at| place.transform_point((*at).into()));
        let (low, high) = places.fold((Vec3::MAX, Vec3::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        seen.push((low.round(), high.round(), shown.get()));
    }
    seen.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    seen
}

/// They are made beside the game: runs it until they are so.
#[track_caller]
fn until_seen(engine: &mut Engine, right: &[(Vec3, Vec3, bool)]) {
    for _ in 0..5000 {
        engine.0.update();
        if seen_afar(engine) == right {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(seen_afar(engine), right);
}

#[test]
fn a_cell_that_is_away_is_seen_as_one_mesh() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut engine = Engine::with(move |app| {
        app.insert_resource(Project(path))
            .insert_resource(Screen::Editor);
    });
    engine.call(json!({"do": "new_scene"}));
    let look = |engine: &mut Engine, x: f32| {
        engine.call(json!({"do": "look", "from": {"eye": [x, 5, 0], "at": [x, 0, 9]}}));
    };
    look(&mut engine, 0.0);
    let cells = engine.spawn(json!({"Cells": {"size": 50, "reach": 60}}));
    let tower = json!({"Shape": {"Cuboid": {"size": [4, 20, 4]}}});
    let tower = put(&mut engine, cells, "Tower", 210.0, tower);
    let hut = json!({"Shape": {"Cylinder": {"radius": 3, "height": 6}}});
    put(&mut engine, cells, "Hut", 190.0, hut);
    // Smaller than a pixel from there.
    put(
        &mut engine,
        cells,
        "Pebble",
        220.0,
        json!({"Shape": {"Sphere": {"radius": 0.01}}}),
    );
    let hidden = json!({"Shape": {"Sphere": {"radius": 9}}, "Visibility": "Hidden"});
    put(&mut engine, cells, "Ghost", 200.0, hidden);
    let both =
        |top: f32, is_shown: bool| [(vec3(187.0, -top, -3.0), vec3(212.0, top, 3.0), is_shown)];
    until_seen(&mut engine, &both(10.0, true));
    assert_eq!(there(&mut engine), [""; 0], "nobody else knows of it");

    look(&mut engine, 200.0);
    until_seen(&mut engine, &both(10.0, false));
    engine.call(
        json!({"do": "set", "id": tower, "component": "Shape", "path": "size.y", "value": 40}),
    );
    look(&mut engine, 0.0);
    until_seen(&mut engine, &both(20.0, true));

    // It stays seen through a save, and goes with its cell.
    engine.call(json!({"do": "save", "path": dir.path().join("a.bsn")}));
    engine.call(json!({"do": "open", "path": dir.path().join("a.bsn")}));
    until_seen(&mut engine, &both(20.0, true));
    engine.call(json!({"do": "new_scene"}));
    until_seen(&mut engine, &[]);
}

#[test]
fn a_loaded_game_shows_nothing_afar_that_is_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut engine = Engine::with(move |app| {
        app.insert_resource(Project(path))
            .insert_resource(Screen::Editor);
    });
    engine.call(json!({"do": "new_scene"}));
    let camera = engine.spawn(json!({"Camera3d": {}}));
    let cells = engine.spawn(json!({"Cells": {"size": 50, "reach": 60}}));
    let tower = |height: f32| json!({"Shape": {"Cuboid": {"size": [4, height, 4]}}});
    let near = put(&mut engine, cells, "Changes", 200.0, tower(20.0));
    put(&mut engine, cells, "Stays", 400.0, tower(20.0));
    engine.call(json!({"do": "save", "path": dir.path().join("a.bsn")}));
    engine.enter(Mode::Paused);
    let seen = |x: f32, top: f32| (vec3(x - 2.0, -top, -2.0), vec3(x + 2.0, top, 2.0), true);
    until_seen(&mut engine, &[seen(200.0, 10.0), seen(400.0, 10.0)]);
    let go = |engine: &mut Engine, x: f32| {
        engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": x}));
        engine.call(json!({"do": "step", "ticks": 2}));
    };
    engine.call(json!({"do": "save_game", "name": "before"}));
    go(&mut engine, 200.0);
    engine.call(
        json!({"do": "set", "id": near, "component": "Shape", "path": "size.y", "value": 40}),
    );
    go(&mut engine, 0.0);
    until_seen(&mut engine, &[seen(200.0, 20.0), seen(400.0, 10.0)]);
    engine.call(json!({"do": "save_game", "name": "after"}));

    // At once what has changed is not seen, and the other cell is still.
    for (name, top) in [("before", 10.0), ("after", 20.0)] {
        engine.call(json!({"do": "load_game", "name": name}));
        assert!(!seen_afar(&mut engine).contains(&seen(200.0, 30.0 - top)));
        assert!(seen_afar(&mut engine).contains(&seen(400.0, 10.0)));
        until_seen(&mut engine, &[seen(200.0, top), seen(400.0, 10.0)]);
    }
}

#[test]
fn land_goes_on_where_its_cells_are_away() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut engine = Engine::with(move |app| {
        app.insert_resource(Project(path))
            .insert_resource(Screen::Editor);
    });
    engine.call(json!({"do": "new_scene"}));
    let land = json!({"Name": "Land", "Transform": {"translation": [1000, 0, 0]}, "Terrain": {"size": [512, 512], "height": 40, "depth": 10}});
    let land = engine.spawn(land);
    engine.call(json!({"do": "split_terrain", "id": land, "across": 2}));
    let bounds = |engine: &mut Engine| {
        let seen = seen_afar(engine);
        let shown = seen.iter().filter(|(.., is_shown)| *is_shown);
        shown
            .map(|(low, high, _)| (low.x, high.x, high.y))
            .collect::<Vec<_>>()
    };
    for _ in 0..5000 {
        engine.0.update();
        if bounds(&mut engine).len() == 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    // The reach is 512 m, and the eye is in the middle of the world.
    let [left, right] = [(744.0, 1000.0, 0.0), (1000.0, 1256.0, 0.0)];
    assert_eq!(bounds(&mut engine), [left, left, right, right]);
}
