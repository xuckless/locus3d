//! What a player can do, as data: from inputs, or by name with `hold`, to what the game's ticks read.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent, GamepadRumbleRequest,
    RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::input::touch::TouchPhase::{self, Canceled, Ended, Moved, Started};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{AppLifecycle, PrimaryWindow};
use common::Engine;
use locus_engine::TICK_HZ;
use locus_engine::action::{self, Reading};
use locus_engine::script::Project;
use locus_protocol::{Actions, Amount, CommandError, Mode, Reply};
use serde_json::{Value, json};
use tempfile::TempDir;

fn input() -> Value {
    json!({"contexts": [
        {"name": "walking", "actions": [
            {"name": "jump", "kind": "button", "bindings": [{"input": "Space"}, {"input": "GamepadSouth"}]},
            {"name": "move", "kind": "axis2", "dead_zone": {"lower": 0.2}, "bindings": [
                {"input": "KeyW", "to": [0, 1]}, {"input": "KeyS", "to": [0, -1]},
                {"input": "KeyA", "to": [-1, 0]}, {"input": "KeyD"},
                {"input": "GamepadLeftStickX"}, {"input": "GamepadLeftStickY", "to": [0, 1]}]},
            {"name": "turn", "kind": "axis2", "bindings": [
                {"input": "MouseX", "to": [0.5, 0]}, {"input": "MouseY", "to": [0, -0.5]}]},
            {"name": "aim", "kind": "axis", "curve": 2, "shares": true, "bindings": [{"input": "GamepadLeftTrigger2"}]},
            {"name": "brace", "kind": "button", "bindings": [{"input": "GamepadLeftTrigger2"}]},
        ]},
        {"name": "menu", "priority": 1, "active": false, "actions": [
            {"name": "confirm", "kind": "button", "bindings": [{"input": "Space"}, {"input": "MouseLeft"}]},
        ]},
    ]})
}

/// What the action `Diary::of` was in each tick.
#[derive(Resource, Default)]
struct Diary {
    of: &'static str,
    ticks: Vec<Reading>,
}

fn write_diary(world: &mut World) {
    let reading = action::read(world, world.resource::<Diary>().of).unwrap();
    world.resource_mut::<Diary>().ticks.push(reading);
}

fn start(dir: &TempDir) -> Engine {
    let mut engine = Engine::with(|app| {
        app.insert_resource(Diary {
            of: "jump",
            ..default()
        })
        .add_systems(FixedUpdate, write_diary);
    });
    engine.0.insert_resource(Project(dir.path().into()));
    engine
}

fn game() -> (Engine, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.json"), input().to_string()).unwrap();
    (start(&dir), dir)
}

impl Engine {
    fn actions(&mut self) -> Actions {
        match self.call(json!({"do": "actions"})) {
            Reply::Actions(actions) => actions,
            other => panic!("{other:?}"),
        }
    }

    fn value(&mut self, action: &str) -> Vec2 {
        match self.actions().values[action] {
            Amount::One(one) => vec2(one, 0.0),
            Amount::Two(two) => two.into(),
        }
    }

    fn step(&mut self, hold: Value) {
        let mut hold = hold;
        hold["do"] = json!("hold");
        self.call(hold);
        self.call(json!({"do": "step", "ticks": 1}));
    }

    fn gamepad(&mut self) -> Entity {
        let gamepad = self.0.world_mut().spawn_empty().id();
        self.0.world_mut().write_message(GamepadConnectionEvent {
            gamepad,
            connection: GamepadConnection::Connected {
                name: "of the test".into(),
                vendor_id: None,
                product_id: None,
            },
        });
        self.0.update();
        gamepad
    }

    fn touch(&mut self, phase: TouchPhase, id: u64, position: Vec2) {
        let mut windows = (self.0.world_mut()).query_filtered::<Entity, With<PrimaryWindow>>();
        let window = windows.single(self.0.world()).unwrap();
        self.0.world_mut().write_message(TouchInput {
            phase,
            position,
            window,
            force: None,
            id,
        });
    }

    fn send(&mut self, event: RawGamepadEvent) {
        self.0.world_mut().write_message(event);
    }
}

fn button(gamepad: Entity, button: GamepadButton, value: f32) -> RawGamepadEvent {
    RawGamepadEvent::Button(RawGamepadButtonChangedEvent {
        gamepad,
        button,
        value,
    })
}

fn axis(gamepad: Entity, axis: GamepadAxis, value: f32) -> RawGamepadEvent {
    RawGamepadEvent::Axis(RawGamepadAxisChangedEvent {
        gamepad,
        axis,
        value,
    })
}

#[test]
fn inputs_become_values() {
    use GamepadAxis::LeftStickX;
    use GamepadButton::{LeftTrigger2, South};
    let (mut engine, _dir) = game();
    let gamepad = engine.gamepad();
    engine.enter(Mode::Paused);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let none: &[RawGamepadEvent] = &[];
    let rows = [
        ("jump", json!({}), none, [0.0, 0.0]),
        ("jump", json!({"keys": ["Space"]}), none, [1.0, 0.0]),
        ("move", json!({"keys": ["KeyW"]}), none, [0.0, 1.0]),
        (
            "move",
            json!({"keys": ["KeyW", "KeyS", "KeyA"]}),
            none,
            [-1.0, 0.0],
        ),
        // No longer than one key alone.
        (
            "move",
            json!({"keys": ["KeyW", "KeyD"]}),
            none,
            [half, half],
        ),
        ("turn", json!({"pointer": [4, 6]}), none, [2.0, -3.0]),
        ("jump", json!({"actions": {"jump": 1}}), none, [1.0, 0.0]),
        (
            "move",
            json!({"actions": {"move": [0.25, -0.5]}}),
            none,
            [0.25, -0.5],
        ),
        // One held by name does not hear its keys.
        (
            "move",
            json!({"keys": ["KeyW"], "actions": {"move": [0, 0]}}),
            none,
            [0.0, 0.0],
        ),
        (
            "jump",
            json!({}),
            &[button(gamepad, South, 1.0)],
            [1.0, 0.0],
        ),
        (
            "jump",
            json!({}),
            &[button(gamepad, South, 0.0)],
            [0.0, 0.0],
        ),
        (
            "move",
            json!({}),
            &[axis(gamepad, LeftStickX, 0.6)],
            [0.5, 0.0],
        ),
        (
            "move",
            json!({}),
            &[axis(gamepad, LeftStickX, 0.15)],
            [0.0, 0.0],
        ),
        (
            "aim",
            json!({}),
            &[button(gamepad, LeftTrigger2, 0.5)],
            [0.25, 0.0],
        ),
        (
            "brace",
            json!({}),
            &[button(gamepad, LeftTrigger2, 0.3)],
            [0.0, 0.0],
        ),
        (
            "brace",
            json!({}),
            &[button(gamepad, LeftTrigger2, 0.8)],
            [1.0, 0.0],
        ),
    ];
    for (action, hold, events, value) in rows {
        for event in events {
            engine.send(event.clone());
        }
        engine.0.update();
        engine.step(hold.clone());
        let now = engine.value(action);
        assert!(
            now.distance(value.into()) < 1e-3,
            "{action} with {hold} {events:?}: {now}"
        );
    }
}

#[test]
fn a_press_is_new_for_one_tick_and_a_playtest_repeats() {
    let holds = [json!({"keys": ["Space"]}), json!({"actions": {"jump": 1}})];
    let mut diaries = Vec::new();
    for hold in holds {
        let (mut engine, _dir) = game();
        for _ in 0..2 {
            engine.enter(Mode::Paused);
            // The second key is no second press.
            for (hold, ticks) in [
                (json!({}), 2),
                (hold.clone(), 3),
                (json!({}), 2),
                (hold.clone(), 1),
            ] {
                engine.step(hold);
                engine.call(json!({"do": "step", "ticks": ticks - 1}));
            }
            engine.call(json!({"do": "stop"}));
            let mut diary = engine.0.world_mut().resource_mut::<Diary>();
            diaries.push(std::mem::take(&mut diary.ticks));
            assert!(engine.actions().values.values().all(|amount| match amount {
                Amount::One(one) => *one == 0.0,
                Amount::Two(two) => *two == [0.0, 0.0],
            }));
        }
    }
    let moments: Vec<_> = (diaries[0].iter())
        .map(|tick| (tick.down, tick.pressed, tick.released))
        .collect();
    let (up, new, down, released) = (
        (false, false, false),
        (true, true, false),
        (true, false, false),
        (false, false, true),
    );
    assert_eq!(moments, [up, up, new, down, down, released, up, new]);
    for diary in &diaries {
        assert_eq!(diary, &diaries[0]);
    }
}

#[test]
fn a_tap_between_two_ticks_is_one_press() {
    let (mut engine, _dir) = game();
    let gamepad = engine.gamepad();
    engine.enter(Mode::Playing);
    engine
        .0
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            0.25 / TICK_HZ,
        )));
    let start = engine.0.world().resource::<Diary>().ticks.len();
    for frame in 0..24 {
        match frame {
            // Down and up in two frames, neither of which need hold a tick.
            4 => engine.send(button(gamepad, GamepadButton::South, 1.0)),
            5 => engine.send(button(gamepad, GamepadButton::South, 0.0)),
            _ => {}
        }
        engine.0.update();
    }
    let ticks = &engine.0.world().resource::<Diary>().ticks[start..];
    assert!(ticks.len() >= 5);
    assert_eq!(ticks.iter().filter(|tick| tick.pressed).count(), 1);
    assert_eq!(ticks.iter().filter(|tick| tick.down).count(), 1);
    assert_eq!(ticks.iter().filter(|tick| tick.released).count(), 1);
}

#[test]
fn an_input_goes_to_the_highest_context_that_is_on() {
    let (mut engine, _dir) = game();
    let space = json!({"keys": ["Space"]});
    let both = |engine: &mut Engine| [engine.value("jump").x, engine.value("confirm").x];
    let turn = |on: bool| json!({"do": "use_context", "name": "menu", "active": on});
    assert_eq!(
        engine.refused(turn(true)),
        CommandError::WrongMode(Mode::Edit)
    );
    for _ in 0..2 {
        // Each game starts as the file says.
        engine.enter(Mode::Paused);
        engine.step(space.clone());
        assert_eq!(both(&mut engine), [1.0, 0.0]);
        engine.call(turn(true));
        assert!(engine.actions().contexts[1].active);
        engine.step(space.clone());
        assert_eq!(both(&mut engine), [0.0, 1.0]);
        // Nothing of the menu is on W.
        engine.step(json!({"keys": ["KeyW"]}));
        assert_eq!(engine.value("move"), Vec2::Y);
        engine.call(turn(false));
        engine.step(space.clone());
        assert_eq!(both(&mut engine), [1.0, 0.0]);
        engine.call(turn(true));
        engine.call(json!({"do": "stop"}));
        assert!(!engine.actions().contexts[1].active);
    }
}

#[test]
fn the_players_own_inputs_are_kept_apart() {
    let (mut engine, dir) = game();
    let jumps = |engine: &mut Engine| {
        engine.enter(Mode::Paused);
        let keys = ["Space", "KeyJ"].map(|key| {
            engine.step(json!({"keys": [key]}));
            engine.value("jump").x
        });
        engine.call(json!({"do": "stop"}));
        keys
    };
    assert_eq!(jumps(&mut engine), [1.0, 0.0]);
    engine.call(json!({"do": "rebind", "action": "jump", "bindings": [{"input": "KeyJ"}]}));
    assert_eq!(jumps(&mut engine), [0.0, 1.0]);
    let project = fs::read_to_string(dir.path().join("input.json")).unwrap();
    assert_eq!(project, input().to_string());

    let mut later = start(&dir);
    assert_eq!(jumps(&mut later), [0.0, 1.0]);
    let actions = later.actions();
    assert_eq!(actions.rebound["jump"][0].input, "KeyJ");
    assert_eq!(actions.contexts[0].actions[0].bindings[0].input, "Space");
    later.call(json!({"do": "rebind", "action": "jump"}));
    assert_eq!(jumps(&mut later), [1.0, 0.0]);
    assert_eq!(later.actions().rebound, BTreeMap::new());
}

#[test]
fn what_is_wrong_is_said_and_changes_nothing() {
    let (mut engine, dir) = game();
    let before = engine.actions();
    let rebind = |bindings: Value| json!({"do": "rebind", "action": "jump", "bindings": bindings});
    let rows = [
        (json!({"do": "hold", "actions": {"jmp": 1}}), "\"jump\""),
        (json!({"do": "hold", "actions": {"move": 1}}), "two numbers"),
        (
            json!({"do": "hold", "actions": {"jump": [1, 0]}}),
            "one number",
        ),
        (json!({"do": "rebind", "action": "mov"}), "\"move\""),
        (rebind(json!([{"input": "Spac"}])), "\"Space\""),
        (
            rebind(json!([{"input": "GamepadSuoth"}])),
            "\"GamepadSouth\"",
        ),
        (
            rebind(json!([{"input": "Space", "dead_zone": {"lower": 1}}])),
            "dead zone",
        ),
    ];
    for (command, reason) in rows {
        let error = engine.refused(command.clone()).to_string();
        assert!(error.contains(reason), "{command}: {error}");
        assert_eq!(engine.actions(), before, "{command}");
    }
    engine.enter(Mode::Paused);
    let error = engine.refused(json!({"do": "use_context", "name": "menus", "active": true}));
    assert!(error.to_string().contains("\"menu\""), "{error}");

    // A broken file is told of, and the last good one goes on.
    let path = dir.path().join("input.json");
    let broken = [
        ("jump", "move", "two actions"),
        ("\"kind\":\"button\"", "\"kind\":\"knob\"", "knob"),
        ("Space", "Spce", "Space"),
        ("bindings", "binding", "binding"),
        ("\"curve\":2", "\"curve\":0", "curve"),
    ];
    for (from, to, reason) in broken {
        fs::write(&path, input().to_string().replace(from, to)).unwrap();
        let error = engine.refused(json!({"do": "actions"})).to_string();
        assert!(
            error.contains("input.json") && error.contains(reason),
            "{to}: {error}"
        );
        engine.step(json!({"keys": ["Space"]}));
        assert!(action::read(engine.0.world(), "jump").unwrap().down, "{to}");
    }
    // One that says the same again lets go of nothing.
    engine.step(json!({"keys": ["Space"]}));
    fs::write(&path, format!("{}\n", input())).unwrap();
    engine.step(json!({}));
    assert!(action::read(engine.0.world(), "jump").unwrap().released);
    // A good one is taken over in the running game.
    fs::write(&path, input().to_string().replace("Space", "KeyJ")).unwrap();
    engine.step(json!({"keys": ["KeyJ"]}));
    assert_eq!(engine.value("jump").x, 1.0);
}

#[test]
fn every_gamepad_rumbles() {
    let (mut engine, _dir) = game();
    let gamepads = [engine.gamepad(), engine.gamepad()];
    let world = engine.0.world_mut();
    action::rumble(world, 2.0, 0.5, 0.25);
    let mut requests: Vec<_> = (world
        .resource_mut::<Messages<GamepadRumbleRequest>>()
        .drain())
    .map(|request| match request {
        GamepadRumbleRequest::Add {
            duration,
            intensity,
            gamepad,
        } => (
            gamepad,
            duration.as_millis(),
            intensity.strong_motor,
            intensity.weak_motor,
        ),
        GamepadRumbleRequest::Stop { .. } => panic!("nothing stops"),
    })
    .collect();
    requests.sort_by_key(|request| request.0);
    let mut expected = gamepads.map(|gamepad| (gamepad, 250, 1.0, 0.5));
    expected.sort_by_key(|request| request.0);
    assert_eq!(requests, expected);
}

#[test]
fn a_finger_on_the_left_is_a_stick_and_one_on_the_right_turns_and_taps() {
    let dir = tempfile::tempdir().unwrap();
    let input = json!({"contexts": [{"name": "walking", "actions": [
        {"name": "move", "kind": "axis2", "bindings": [
            {"input": "TouchStickX"}, {"input": "TouchStickY", "to": [0, 1]}]},
        {"name": "turn", "kind": "axis2", "bindings": [
            {"input": "TouchTurnX", "to": [0.5, 0]}, {"input": "TouchTurnY", "to": [0, -0.5]}]},
        {"name": "jump", "kind": "button", "bindings": [{"input": "TouchTap"}]},
    ]}]});
    fs::write(dir.path().join("input.json"), input.to_string()).unwrap();
    let mut engine = start(&dir);
    engine.enter(Mode::Paused);
    // The window is 1280 wide. What the fingers do before each tick, and what the actions are in it.
    type Row<'a> = (&'a [(TouchPhase, u64, [f32; 2])], [f32; 2], [f32; 2], f32);
    let rows: [Row; 10] = [
        (&[(Started, 1, [200.0, 500.0])], [0.0, 0.0], [0.0, 0.0], 0.0),
        (&[(Moved, 1, [230.0, 500.0])], [0.5, 0.0], [0.0, 0.0], 0.0),
        // It stays pushed, and no farther than to its end.
        (&[(Moved, 1, [200.0, 100.0])], [0.0, 1.0], [0.0, 0.0], 0.0),
        (&[], [0.0, 1.0], [0.0, 0.0], 0.0),
        // Another turns meanwhile, also when it comes over to the left.
        (
            &[(Started, 2, [700.0, 300.0]), (Moved, 2, [600.0, 320.0])],
            [0.0, 1.0],
            [-50.0, -10.0],
            0.0,
        ),
        (&[], [0.0, 1.0], [0.0, 0.0], 0.0),
        (&[(Ended, 2, [600.0, 320.0])], [0.0, 1.0], [0.0, 0.0], 0.0),
        // Down and up again between two ticks.
        (
            &[(Started, 3, [900.0, 300.0]), (Ended, 3, [900.0, 300.0])],
            [0.0, 1.0],
            [0.0, 0.0],
            1.0,
        ),
        (
            &[(Started, 4, [900.0, 300.0]), (Canceled, 4, [900.0, 300.0])],
            [0.0, 1.0],
            [0.0, 0.0],
            0.0,
        ),
        (&[(Ended, 1, [200.0, 100.0])], [0.0, 0.0], [0.0, 0.0], 0.0),
    ];
    for (row, (touches, moves, turns, jumps)) in rows.into_iter().enumerate() {
        for (phase, id, position) in touches {
            engine.touch(*phase, *id, (*position).into());
        }
        engine.step(json!({}));
        let is = ["move", "turn", "jump"].map(|action| engine.value(action));
        assert_eq!(
            is,
            [moves.into(), turns.into(), vec2(jumps, 0.0)],
            "row {row}"
        );
    }

    engine.touch(Started, 5, vec2(200.0, 500.0));
    engine.touch(Moved, 5, vec2(260.0, 500.0));
    engine.step(json!({}));
    assert_eq!(engine.value("move"), Vec2::X);
    // Nobody says that the finger goes up when the app is put away.
    engine.0.world_mut().write_message(AppLifecycle::Suspended);
    engine.step(json!({}));
    assert_eq!(engine.value("move"), Vec2::ZERO);
}
