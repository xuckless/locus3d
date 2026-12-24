//! The pointer in the engine's own window: caught by a click while a camera turns by it, and let go again.

mod common;

use bevy::input::ButtonState::{self, Pressed, Released};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use common::Engine;
use locus_engine::Screen;
use locus_engine::script::Project;
use locus_protocol::{Mode, Reply};
use serde_json::{Value, json};

/// An engine that plays, as in a window of its own, with a camera that turns by `look`.
fn playing(camera: Value) -> (Engine, tempfile::TempDir) {
    let project = tempfile::tempdir().unwrap();
    let input = json!({"contexts": [
        {"name": "walking", "actions": [
            {"name": "look", "kind": "axis2", "bindings": [{"input": "KeyL"}, {"input": "MouseX"}]},
            {"name": "keys", "kind": "axis2", "bindings": [{"input": "KeyK"}]},
            {"name": "hit", "kind": "button", "bindings": [{"input": "MouseLeft"}]}]}]});
    std::fs::write(project.path().join("input.json"), input.to_string()).unwrap();
    let directory = Project(project.path().into());
    let mut engine = Engine::with(|app| {
        app.insert_resource(directory)
            .insert_resource(Screen::Window);
    });
    engine.spawn(camera);
    engine.enter(Mode::Playing);
    engine.0.update();
    (engine, project)
}

fn following(action: &str) -> Value {
    json!({"Camera3d": {}, "Follow": {"turned_by": action}})
}

fn is_caught(engine: &mut Engine) -> bool {
    let world = engine.0.world_mut();
    let mut cursors = world.query_filtered::<&CursorOptions, With<PrimaryWindow>>();
    let cursor = cursors.single(world).unwrap();
    assert_eq!(cursor.visible, cursor.grab_mode == CursorGrabMode::None);
    !cursor.visible
}

fn click(engine: &mut Engine) {
    engine.button(Pressed);
    engine.button(Released);
}

fn focus(engine: &mut Engine, focused: bool) {
    let world = engine.0.world_mut();
    let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
    windows.single_mut(world).unwrap().focused = focused;
    engine.0.update();
}

fn escape(engine: &mut Engine, state: ButtonState) {
    engine.key(KeyCode::Escape, state);
    engine.0.update();
}

#[test]
fn a_click_catches_it_only_while_a_camera_turns_by_it() {
    for (camera, expected) in [
        (following("look"), true),
        (following("keys"), false),
        (json!({"Camera3d": {}}), false),
    ] {
        let (mut engine, _project) = playing(camera.clone());
        assert!(!is_caught(&mut engine), "{camera}: before the click");
        click(&mut engine);
        assert_eq!(is_caught(&mut engine), expected, "{camera}");
    }
}

#[test]
fn it_is_let_go_and_waits_for_the_next_click() {
    type Step = fn(&mut Engine);
    let rows: [(&str, Step, Step); 5] = [
        (
            "Escape",
            |engine| escape(engine, Pressed),
            |engine| escape(engine, Released),
        ),
        (
            "focus",
            |engine| focus(engine, false),
            |engine| focus(engine, true),
        ),
        (
            "pause",
            |engine| engine.enter(Mode::Paused),
            |engine| engine.enter(Mode::Playing),
        ),
        (
            "stop",
            |engine| drop(engine.call(json!({"do": "stop"}))),
            |engine| engine.enter(Mode::Playing),
        ),
        (
            "a menu",
            |engine| {
                drop(engine.call(json!({"do": "use_context", "name": "walking", "active": false})))
            },
            |engine| {
                drop(engine.call(json!({"do": "use_context", "name": "walking", "active": true})))
            },
        ),
    ];
    for (what, lets_go, back) in rows {
        let (mut engine, _project) = playing(following("look"));
        click(&mut engine);
        assert!(is_caught(&mut engine), "{what}");
        lets_go(&mut engine);
        engine.0.update();
        assert!(!is_caught(&mut engine), "{what}");
        back(&mut engine);
        engine.0.update();
        assert!(!is_caught(&mut engine), "{what}: only a click catches it");
        click(&mut engine);
        assert!(is_caught(&mut engine), "{what}: again");
    }
}

#[test]
fn the_click_that_catches_it_is_none_in_the_game() {
    let (mut engine, _project) = playing(following("look"));
    let hits = |engine: &mut Engine| match engine.call(json!({"do": "actions"})) {
        Reply::Actions(actions) => json!(actions.values["hit"]) == json!(1.0),
        other => panic!("{other:?}"),
    };
    engine.button(Pressed);
    engine.0.update();
    assert!(!hits(&mut engine), "the first");
    engine.button(Released);
    engine.button(Pressed);
    engine.0.update();
    assert!(hits(&mut engine), "the second");
}
