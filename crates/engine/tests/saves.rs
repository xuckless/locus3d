//! Saved games go on from where they were, also over a scene that has changed since, and replays end as the game did.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Mode, Replayed, Reply, SavedGame};
use serde_json::{Value, json};
use tempfile::TempDir;

fn engine(project: &Path) -> Engine {
    let path = project.to_path_buf();
    Engine::with(move |app| {
        app.insert_resource(Project(path));
    })
}

/// A project whose scene has a floor and a ball in the air that moves on.
fn game() -> (Engine, TempDir, [Id; 2], PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = engine(dir.path());
    engine.call(json!({"do": "new_scene"}));
    let floor = engine.spawn(json!({"Name": "Floor", "Solid": {"Of": {"Cuboid": {"size": [40, 1, 40]}}}, "RigidBody": "Static"}));
    let ball = engine.spawn(json!({"Name": "Ball", "Solid": {"Of": {"Sphere": {"radius": 0.5}}}, "RigidBody": "Dynamic", "Transform": {"translation": [0, 60, 0]}}));
    let scene = dir.path().join("main.bsn");
    engine.call(json!({"do": "save", "path": scene}));
    (engine, dir, [floor, ball], scene)
}

fn set(engine: &mut Engine, id: Id, component: &str, path: &str, value: Value) {
    engine
        .call(json!({"do": "set", "id": id, "component": component, "path": path, "value": value}));
}

fn step(engine: &mut Engine, ticks: u32) {
    engine.call(json!({"do": "step", "ticks": ticks}));
}

fn games(engine: &mut Engine) -> Vec<SavedGame> {
    match engine.call(json!({"do": "saved_games"})) {
        Reply::SavedGames(games) => games,
        other => panic!("{other:?}"),
    }
}

fn replay(engine: &mut Engine, path: &Path) -> Replayed {
    match engine.call(json!({"do": "replay", "path": path})) {
        Reply::Replayed(replayed) => replayed,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_saved_game_goes_on_from_where_it_was() {
    let (mut engine, dir, [floor, ball], scene) = game();
    let before = engine.scene();
    engine.enter(Mode::Paused);
    step(&mut engine, 30);
    let made = engine.spawn(json!({"Name": "Made", "Transform": {"translation": [1, 2, 3]}}));
    engine.call(json!({"do": "remove", "id": floor, "components": ["Solid"]}));
    engine.call(json!({"do": "save_game", "name": "slot 1", "about": {"level": 2}}));
    let saved = engine.scene();
    step(&mut engine, 30);
    let later = engine.scene();
    engine.call(json!({"do": "despawn", "id": made}));
    engine.call(json!({"do": "load_game", "name": "slot 1"}));
    assert_eq!(engine.scene(), saved);
    assert_eq!(
        (engine.status().mode, engine.status().tick),
        (Mode::Paused, 30)
    );
    // It is as fast as it was.
    step(&mut engine, 30);
    assert_eq!(engine.scene(), later);
    engine.call(json!({"do": "stop"}));
    assert_eq!(engine.scene(), before);

    // By another engine, from the scene.
    let mut other = self::engine(dir.path());
    other.call(json!({"do": "open", "path": scene}));
    let [game] = &games(&mut other)[..] else {
        panic!("one game");
    };
    assert_eq!((game.name.as_str(), game.tick), ("slot 1", 30));
    assert_eq!(game.about, json!({"level": 2}));
    assert_eq!(game.scene.as_deref(), Some("main.bsn"));
    other.call(json!({"do": "load_game", "name": "slot 1"}));
    assert_eq!(other.scene(), saved);
    // What the game makes next is new.
    assert!(other.spawn(json!({})) > made);
    other.call(json!({"do": "stop"}));
    assert_eq!(other.scene(), before);
    assert!(!other.status().unsaved);
    assert!(other.get(ball).components.contains_key("Solid"));
    other.call(json!({"do": "delete_game", "name": "slot 1"}));
    assert_eq!(games(&mut other), []);
}

#[test]
fn an_old_game_goes_on_in_a_newer_scene() {
    let (mut engine, _dir, [floor, ball], _) = game();
    let lamp = engine.spawn(json!({"Name": "Lamp"}));
    engine.call(json!({"do": "save"}));
    engine.enter(Mode::Paused);
    step(&mut engine, 10);
    let made = engine.spawn(json!({"Name": "Made"}));
    set(&mut engine, lamp, "Name", "", json!("Lit"));
    engine.call(json!({"do": "save_game", "name": "old"}));
    let place = engine.get(ball).components["Transform"].clone();
    engine.call(json!({"do": "stop"}));

    set(&mut engine, floor, "Name", "", json!("Ice"));
    set(&mut engine, ball, "Name", "", json!("Globe"));
    engine.call(json!({"do": "despawn", "id": lamp}));
    let new = engine.spawn(json!({"Name": "New"}));
    engine.call(json!({"do": "save"}));
    engine.call(json!({"do": "load_game", "name": "old"}));
    let name = |engine: &mut Engine, id| engine.get(id).name.unwrap();
    assert_eq!(name(&mut engine, floor), "Ice");
    assert_eq!(name(&mut engine, ball), "Globe");
    assert_eq!(engine.get(ball).components["Transform"], place);
    assert_eq!(name(&mut engine, new), "New");
    assert_eq!(name(&mut engine, made), "Made");
    engine.refused(json!({"do": "get", "id": lamp}));
}

#[test]
fn cells_that_are_away_are_saved_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = engine(dir.path());
    engine.call(json!({"do": "new_scene"}));
    let camera = engine.spawn(json!({"Camera3d": {}}));
    let cells = engine.spawn(json!({"Cells": {"size": 50, "reach": 60}}));
    let put = |engine: &mut Engine, name: &str, x: f32| {
        let spawn = json!({"do": "spawn", "parent": cells, "components": {"Name": name, "Transform": {"translation": [x, 0, 0]}}});
        match engine.call(spawn) {
            Reply::Spawned(id) => id,
            other => panic!("{other:?}"),
        }
    };
    let far = put(&mut engine, "Far", 500.0);
    let taken = put(&mut engine, "Taken", 1000.0);
    let same = put(&mut engine, "Same", 1500.0);
    let mover = put(&mut engine, "Mover", 0.0);
    engine.call(json!({"do": "save", "path": dir.path().join("wide.bsn")}));
    engine.enter(Mode::Paused);
    step(&mut engine, 1);
    let go = |engine: &mut Engine, x: f32| {
        set(engine, camera, "Transform", "translation.x", json!(x));
        step(engine, 2);
    };
    go(&mut engine, 500.0);
    set(&mut engine, far, "Name", "", json!("Seen"));
    go(&mut engine, 1000.0);
    engine.call(json!({"do": "despawn", "id": taken}));
    // Into a cell that nothing was in yet.
    set(&mut engine, mover, "Transform", "translation.x", json!(300));
    go(&mut engine, 0.0);
    engine.call(json!({"do": "save_game", "name": "wide"}));
    let all = [far, same, mover].map(|id| engine.get(id));
    engine.call(json!({"do": "stop"}));
    assert_eq!(engine.get(far).name.as_deref(), Some("Far"));
    engine.call(json!({"do": "load_game", "name": "wide"}));
    assert_eq!([far, same, mover].map(|id| engine.get(id)), all);
    engine.refused(json!({"do": "get", "id": taken}));
    go(&mut engine, 500.0);
    assert_eq!(engine.get(far).name.as_deref(), Some("Seen"));
}

#[test]
fn what_cannot_be_saved_or_loaded_says_why() {
    let (mut engine, dir, _, scene) = game();
    let refused = engine.refused(json!({"do": "save_game", "name": "a"}));
    assert_eq!(refused, CommandError::WrongMode(Mode::Edit));
    engine.enter(Mode::Paused);
    for name in ["", "../a", " a", "a/b"] {
        engine.refused(json!({"do": "save_game", "name": name}));
    }
    engine.call(json!({"do": "save_game", "name": "a"}));
    let mut because = |json: Value, reason: &str| {
        let error = engine.refused(json).to_string();
        assert!(error.contains(reason), "{error}");
    };
    because(json!({"do": "load_game", "name": "b"}), "no saved game");
    because(json!({"do": "replay", "path": scene}), "not possible");
    let file = dir.path().join("saves/a.save.json");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\"version\":1", "\"version\":99")).unwrap();
    because(json!({"do": "load_game", "name": "a"}), "newer version");
    fs::write(&file, &text[..text.len() / 2]).unwrap();
    because(json!({"do": "load_game", "name": "a"}), "broken");
    fs::write(&file, text).unwrap();
    engine.call(json!({"do": "stop"}));
    engine.call(json!({"do": "save", "path": dir.path().join("other.bsn")}));
    let error = engine.refused(json!({"do": "load_game", "name": "a"}));
    assert!(error.to_string().contains("main.bsn"), "{error}");
    engine.spawn(json!({}));
    let error = engine.refused(json!({"do": "record", "path": dir.path().join("r")}));
    assert!(error.to_string().contains("save it first"), "{error}");
}

const COUNTER: &str = r#"
import { get, loadGame, pressed, saveGame, savedGames, set, type Id } from "locus";
let count = 0;
export function tick(mine: Id[]): void {
  count += 1;
  if (pressed("F5")) saveGame("quick", count);
  if (pressed("F9")) loadGame("quick");
  for (const id of mine) set(id, "Name", `${count} ${savedGames().length}`);
}
export function saving(self: Id): number { return count; }
export function loading(self: Id, data: number): void { count = data; }
"#;

/// A scene with that script, which saves and loads by itself.
fn counting() -> (Engine, TempDir, Id) {
    let (mut engine, dir, _, _) = game();
    fs::write(dir.path().join("counter.ts"), COUNTER).unwrap();
    let counter = engine.spawn(json!({"Script": {"file": "counter.ts"}, "Name": ""}));
    engine.call(json!({"do": "save"}));
    (engine, dir, counter)
}

fn press(engine: &mut Engine, key: &str) {
    engine.call(json!({"do": "hold", "keys": [key]}));
    step(engine, 1);
    engine.call(json!({"do": "hold"}));
}

#[test]
fn scripts_save_and_load_and_keep_their_variables() {
    let (mut engine, _dir, counter) = counting();
    engine.enter(Mode::Paused);
    step(&mut engine, 4);
    press(&mut engine, "F5");
    step(&mut engine, 3);
    assert_eq!(engine.get(counter).name.as_deref(), Some("8 1"));
    press(&mut engine, "F9");
    assert_eq!(engine.status().tick, 5);
    assert_eq!(engine.get(counter).name.as_deref(), Some("5 0"));
    step(&mut engine, 1);
    assert_eq!(engine.get(counter).name.as_deref(), Some("6 1"));
}

#[test]
fn a_replay_ends_as_the_game_did() {
    let (mut engine, dir, counter) = counting();
    let path = dir.path().join("game.replay.jsonl");
    engine.enter(Mode::Paused);
    step(&mut engine, 1);
    press(&mut engine, "F5");
    engine.call(json!({"do": "stop"}));
    let own = games(&mut engine);

    // Played, not stepped, with commands at times that are not planned, and with games saved and loaded.
    engine.call(json!({"do": "record", "path": path}));
    engine.call(json!({"do": "play"}));
    let mut made = Id(0);
    for round in 0..40 {
        match round {
            5 => made = engine.spawn(json!({"RigidBody": "Dynamic", "Solid": {"Of": {"Sphere": {"radius": 0.5}}}, "Transform": {"translation": [0.2, 50, 0]}})),
            10 => drop(engine.call(json!({"do": "hold", "keys": ["F5"]}))),
            20 => drop(engine.call(json!({"do": "hold", "keys": ["F9"], "pointer": [1, 2]}))),
            _ => {}
        }
        engine.0.update();
    }
    engine.call(json!({"do": "pause"}));
    step(&mut engine, 20);
    let ended = engine.scene();
    engine.call(json!({"do": "stop"}));
    assert_eq!(games(&mut engine), own, "the player's own are as they were");

    let same = replay(&mut engine, &path);
    assert_eq!((same.same, &same.differs[..]), (Some(true), &[][..]));
    assert!(same.ticks > 50, "{same:?}");
    assert_eq!(engine.scene(), ended);
    assert!(ended.iter().any(|entity| entity.id == made));
    engine.call(json!({"do": "stop"}));
    assert_eq!(games(&mut engine), own);

    // A change of the game that it shows.
    let script = COUNTER.replace("count += 1", "count += 2");
    fs::write(dir.path().join("counter.ts"), script).unwrap();
    engine.call(json!({"do": "scripts"}));
    let other = replay(&mut engine, &path);
    assert_eq!(
        (other.same, &other.differs[..]),
        (Some(false), &[counter][..])
    );
    engine.call(json!({"do": "stop"}));

    // Looked at by a person, who has no say in it.
    engine.call(json!({"do": "replay", "path": path, "watch": true}));
    while engine.status().mode == Mode::Playing {
        engine.key(KeyCode::KeyW, bevy::input::ButtonState::Pressed);
        engine.0.update();
    }
    assert_eq!(engine.status().mode, Mode::Paused);
}
