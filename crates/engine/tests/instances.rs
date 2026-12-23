//! Scenes that stand in other scenes: what comes in, what is kept of a change, and what is refused.

mod common;

use std::fs;

use bevy::prelude::*;
use common::Engine;
use locus_engine::instance::inner_id;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Mode, Reply};
use serde_json::{Value, json};
use tempfile::TempDir;

/// An empty scene of the project in `dir`.
fn engine(dir: &TempDir) -> Engine {
    let mut engine = Engine::new();
    engine.0.insert_resource(Project(dir.path().into()));
    engine
}

/// A project with a tree (a trunk 0 with a crown 1 on it) and a grove of two trees (a floor 0, the trees 1 and 2).
fn project() -> (Engine, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let scenes = [
        (
            "tree.bsn",
            vec![
                json!({"do": "spawn", "components": {"Name": "Trunk", "Shape": {"Cylinder": {"radius": 0.5, "height": 2}}, "Solid": {}}}),
                json!({"do": "spawn", "parent": 0, "components": {"Name": "Crown", "Shape": {"Sphere": {"radius": 1}}, "Transform": {"translation": [0, 3, 0]}}}),
            ],
        ),
        (
            "grove.bsn",
            vec![
                json!({"do": "spawn", "components": {"Name": "Floor"}}),
                json!({"do": "spawn", "parent": 0, "components": {"Name": "Left", "Instance": "tree.bsn", "Transform": {"translation": [-5, 0, 0]}}}),
                json!({"do": "spawn", "parent": 0, "components": {"Name": "Right", "Instance": "tree.bsn", "Transform": {"translation": [5, 0, 0]}}}),
            ],
        ),
    ];
    for (file, edits) in scenes {
        let mut engine = engine(&dir);
        for edit in edits {
            engine.call(edit);
        }
        engine.call(json!({"do": "save", "path": dir.path().join(file)}));
    }
    (engine(&dir), dir)
}

/// Writes a scene file as another program would.
fn rewrite(dir: &TempDir, file: &str, from: &str, to: &str) {
    let path = dir.path().join(file);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{from} in {text}");
    fs::write(path, text.replace(from, to)).unwrap();
}

fn name(engine: &mut Engine, id: Id) -> Option<String> {
    engine.get(id).name
}

fn set(id: Id, component: &str, path: &str, value: Value) -> Value {
    json!({"do": "set", "id": id, "component": component, "path": path, "value": value})
}

#[test]
fn inner_ids_never_change() {
    // Scene files hold them.
    let rows = [
        (0, 0, 4503599627370496),
        (3, 1, 5492058513680168),
        (3, 2, 8177416533536397),
    ];
    let ids: Vec<u64> = rows
        .iter()
        .map(|row| inner_id(Id(row.0), Id(row.1)).0)
        .collect();
    assert_eq!(ids, rows.map(|row| row.2));
    for id in ids {
        assert!(Id(id).is_inner() && id < 1 << 53);
    }
}

#[test]
fn an_instance_brings_its_file_and_keeps_only_what_differs() {
    let (mut engine, dir) = project();
    let one = engine.spawn(json!({"Instance": "grove.bsn"}));
    let two =
        engine.spawn(json!({"Instance": "tree.bsn", "Transform": {"translation": [0, 0, 20]}}));
    assert_eq!(engine.scene().len(), 2 + 7 + 2);
    let left = inner_id(one, Id(1));
    let crown = inner_id(one, inner_id(Id(1), Id(1)));
    let trunk = inner_id(one, inner_id(Id(1), Id(0)));
    assert_eq!(engine.get(crown).parent, Some(trunk));
    assert_eq!(engine.get(trunk).parent, Some(left));
    assert_eq!(
        name(&mut engine, inner_id(two, Id(1))).as_deref(),
        Some("Crown")
    );

    // It is seen and hit like the rest.
    let Reply::Hit(Some(hit)) =
        engine.call(json!({"do": "cast", "from": [-5, 0, 9], "direction": [0, 0, -1]}))
    else {
        panic!("the left trunk is in the way")
    };
    assert_eq!(hit.id, trunk);
    let Reply::Seen(seen) =
        engine.call(json!({"do": "look", "from": {"eye": [0, 3, 30], "at": [0, 0, 0]}}))
    else {
        panic!()
    };
    assert!(seen.iter().any(|seen| seen.id == crown));

    // Every way to differ, and one of its own below.
    for edit in [
        set(crown, "Name", "", json!("Red crown")),
        json!({"do": "insert", "id": trunk, "components": {"RigidBody": "Static"}}),
        json!({"do": "remove", "id": trunk, "components": ["Solid"]}),
        json!({"do": "spawn", "parent": crown, "components": {"Name": "Nest"}}),
        // Below one that is as in its file.
        json!({"do": "spawn", "parent": inner_id(two, Id(1)), "components": {"Name": "Owl"}}),
    ] {
        engine.call(edit);
    }
    let scene = engine.scene();
    let path = dir.path().join("world.bsn");
    engine.call(json!({"do": "save", "path": path}));
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        !text.contains("Trunk") && !text.contains("Sphere"),
        "the tree is not copied: {text}"
    );
    for kept in [
        "grove.bsn",
        "Red crown",
        "Static",
        "Nest",
        "Owl",
        "locus::Without",
    ] {
        assert!(text.contains(kept), "{kept} in {text}");
    }

    let ways: [&[Value]; 4] = [
        &[json!({"do": "open", "path": path})],
        &[
            json!({"do": "pause"}),
            json!({"do": "step", "ticks": 3}),
            json!({"do": "despawn", "id": crown}),
            json!({"do": "stop"}),
        ],
        &[json!({"do": "despawn", "id": one}), json!({"do": "undo"})],
        &[
            json!({"do": "insert", "id": one, "components": {"Instance": "tree.bsn"}}),
            json!({"do": "undo"}),
        ],
    ];
    for way in ways {
        for command in way {
            engine.call(command.clone());
        }
        assert_eq!(engine.scene(), scene, "after {way:?}");
    }
    engine.call(json!({"do": "save"}));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    // Without the component nothing of it is left, and nothing below it.
    engine.call(json!({"do": "remove", "id": one, "components": ["Instance"]}));
    engine.call(json!({"do": "insert", "id": two, "components": {"Instance": ""}}));
    let left: Vec<Id> = engine.scene().iter().map(|entity| entity.id).collect();
    assert_eq!(left, [one, two]);
}

#[test]
fn undo_and_redo_go_through_every_change_of_an_instance() {
    let (mut engine, _dir) = project();
    let tree = Id(0);
    let crown = inner_id(tree, Id(1));
    let edits = [
        json!({"do": "spawn", "components": {"Instance": "tree.bsn"}}),
        set(crown, "Transform", "translation.y", json!(7)),
        json!({"do": "spawn", "parent": crown, "components": {}}),
        json!({"do": "reparent", "id": 1, "parent": inner_id(tree, Id(0))}),
        json!({"do": "insert", "id": 0, "components": {"Instance": "grove.bsn"}}),
        json!({"do": "remove", "id": 0, "components": ["Instance"]}),
        json!({"do": "despawn", "id": 0}),
    ];
    let mut scenes = vec![engine.scene()];
    for edit in edits {
        engine.call(edit);
        scenes.push(engine.scene());
    }
    for scene in scenes.iter().rev().skip(1) {
        engine.call(json!({"do": "undo"}));
        assert_eq!(&engine.scene(), scene);
    }
    for scene in &scenes[1..] {
        engine.call(json!({"do": "redo"}));
        assert_eq!(&engine.scene(), scene);
    }
}

#[test]
fn a_change_of_the_file_shows_wherever_it_stands() {
    let (mut engine, dir) = project();
    let grove = engine.spawn(json!({"Instance": "grove.bsn"}));
    let [left, right] = [Id(1), Id(2)].map(|tree| inner_id(grove, inner_id(tree, Id(1))));
    engine.call(set(left, "Transform", "translation.y", json!(9)));
    engine.call(set(left, "Name", "", json!("Mine")));
    let path = dir.path().join("world.bsn");
    engine.call(json!({"do": "save", "path": path}));
    let names = |engine: &mut Engine| [left, right].map(|id| name(engine, id).unwrap());

    rewrite(&dir, "tree.bsn", "Crown", "Canopy");
    engine.0.update();
    assert_eq!(names(&mut engine), ["Mine", "Canopy"], "at once");
    assert!(!engine.status().unsaved, "nothing here changed");
    // What was done before is still undone.
    engine.call(json!({"do": "undo"}));
    assert_eq!(names(&mut engine), ["Canopy", "Canopy"]);
    engine.call(json!({"do": "redo"}));

    // Not into a running game, but after it.
    engine.call(json!({"do": "pause"}));
    rewrite(&dir, "tree.bsn", "Canopy", "Treetop");
    engine.0.update();
    assert_eq!(names(&mut engine), ["Mine", "Canopy"]);
    engine.call(json!({"do": "stop"}));
    engine.0.update();
    assert_eq!(names(&mut engine), ["Mine", "Treetop"]);

    // Broken or gone, the last good one stays, and nothing is lost by saving.
    let good = fs::read_to_string(dir.path().join("tree.bsn")).unwrap();
    let scene = engine.scene();
    let saved = fs::read_to_string(&path).unwrap();
    for broken in [Some("locus::Id("), None] {
        match broken {
            Some(text) => fs::write(dir.path().join("tree.bsn"), text).unwrap(),
            None => fs::remove_file(dir.path().join("tree.bsn")).unwrap(),
        }
        engine.0.update();
        assert_eq!(engine.scene(), scene);
        engine.call(json!({"do": "save"}));
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        let error = engine.refused(json!({"do": "open", "path": path}));
        assert!(
            matches!(&error, CommandError::File(text) if text.contains("tree.bsn")),
            "{error}"
        );
        assert_eq!(engine.scene(), scene);
    }
    fs::write(dir.path().join("tree.bsn"), good.replace("Treetop", "Last")).unwrap();
    engine.0.update();
    assert_eq!(names(&mut engine), ["Mine", "Last"]);

    // A changed entity that its file no longer has goes, and what was put below it stays with the instance.
    let nest = engine.spawn(json!({"Name": "Nest"}));
    engine.call(json!({"do": "reparent", "id": nest, "parent": left}));
    engine.call(json!({"do": "save"}));
    let mut tree = Engine::new();
    tree.call(json!({"do": "open", "path": dir.path().join("tree.bsn")}));
    tree.call(json!({"do": "despawn", "id": 1}));
    tree.call(json!({"do": "save"}));
    engine.0.update();
    for _ in 0..2 {
        assert_eq!(engine.get(nest).parent, Some(grove));
        assert_eq!(
            engine.refused(json!({"do": "get", "id": left})),
            CommandError::NoEntity(left)
        );
        engine.call(json!({"do": "open", "path": path}));
    }
}

#[test]
fn what_an_instance_cannot_hold_is_refused_and_changes_nothing() {
    let (mut engine, dir) = project();
    let circle = "locus::Id(0) locus::Instance(\"b.bsn\")";
    fs::write(dir.path().join("a.bsn"), circle).unwrap();
    fs::write(dir.path().join("b.bsn"), circle.replace("b.bsn", "a.bsn")).unwrap();
    fs::write(
        dir.path().join("lost.bsn"),
        circle.replace("b.bsn", "gone.bsn"),
    )
    .unwrap();
    fs::write(
        dir.path().join("odd.bsn"),
        format!("locus::Id({})", inner_id(Id(0), Id(0)).0),
    )
    .unwrap();
    let grove = engine.spawn(json!({"Instance": "grove.bsn"}));
    let tree = inner_id(grove, Id(1));
    let crown = inner_id(grove, inner_id(Id(1), Id(1)));
    engine.call(json!({"do": "save", "path": dir.path().join("world.bsn")}));
    fs::write(
        dir.path().join("uses.bsn"),
        circle.replace("b.bsn", "world.bsn"),
    )
    .unwrap();
    let scene = engine.scene();
    let instance = |file: &str| json!({"do": "spawn", "components": {"Instance": file}});
    let open = |file: &str| json!({"do": "open", "path": dir.path().join(file)});
    let rows = [
        (instance("a.bsn"), "a.bsn > b.bsn > a.bsn"),
        (instance("gone.bsn"), "gone.bsn"),
        (instance("lost.bsn"), "lost.bsn > gone.bsn"),
        (instance("uses.bsn"), "world.bsn"),
        (instance("world.bsn"), "world.bsn"),
        (instance("/etc/passwd"), "inside the project"),
        (instance("../tree.bsn"), "inside the project"),
        (instance("tree.glb"), "inside the project"),
        (open("a.bsn"), "b.bsn > a.bsn > b.bsn"),
        (open("lost.bsn"), "gone.bsn"),
        (open("odd.bsn"), "instance"),
        (
            json!({"do": "save", "path": dir.path().join("tree.bsn")}),
            "tree.bsn",
        ),
        (json!({"do": "despawn", "id": crown}), "part of grove.bsn"),
        (json!({"do": "reparent", "id": crown}), "part of grove.bsn"),
        (
            json!({"do": "remove", "id": tree, "components": ["Instance"]}),
            "part of grove.bsn",
        ),
        (
            json!({"do": "insert", "id": crown, "components": {"Instance": "tree.bsn"}}),
            "part of grove.bsn",
        ),
    ];
    for (command, reason) in rows {
        let error = engine.refused(command.clone()).to_string();
        assert!(error.contains(reason), "{command}: {error}");
        assert_eq!(engine.scene(), scene, "{command}");
    }
    // A game may do as it likes with them; Stop puts it right.
    for mode in [Mode::Playing, Mode::Paused] {
        engine.enter(mode);
        engine.call(json!({"do": "reparent", "id": crown}));
        engine.call(json!({"do": "despawn", "id": tree}));
        assert_eq!(engine.get(crown).parent, None);
        engine.call(json!({"do": "stop"}));
        assert_eq!(engine.scene(), scene);
    }
}
