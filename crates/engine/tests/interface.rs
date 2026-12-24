//! The game's interface: where its boxes lie, what they say in which language, and who presses them.

mod common;
#[path = "common/hands.rs"]
mod hands;

use std::fs;

use bevy::input::ButtonState::{Pressed, Released};
use bevy::input::gamepad::GamepadButton::{DPadDown, East, South};
use bevy::input::touch::TouchPhase::{Ended, Moved, Started};
use bevy::prelude::*;
use common::Engine;
use hands::button;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Interface, Mode, Reply, ShownBox};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Of what an entity hears, it makes its name.
const HEARS: &str = r#"
import { down, get, pressed, set, translate, type Id } from "locus";
let ticks = 0;
export function heard(self: Id, data: unknown, from: Id): void {
  set(self, "Name", `${get(self, "Name")} ${get(from, "Name")}:${JSON.stringify(data)}`);
}
export function shut(self: Id, data: unknown, from: Id): void {
  set(from, "Visibility", "Hidden");
}
export function tick(mine: Id[]): void {
  ticks += 1;
  for (const id of mine) if (pressed("Enter") || down("GamepadSouth" as "KeyW") || pressed("MouseLeft")) set(id, "Name", get(id, "Name") + " blow");
}
"#;

const ENGLISH: &str = "
start = Start
coins = { $coins ->
    [one] One coin
   *[other] { $coins } coins
}
bye = Farewell
";
const GERMAN: &str = "start = Los geht’s\n";

struct Stage {
    engine: Engine,
    dir: TempDir,
}

/// The view has 1280 times 720 pixels, so one of the interface is two thirds of one of these.
fn stage() -> Stage {
    let dir = tempfile::tempdir().unwrap();
    let input = json!({"contexts": [{"name": "all", "actions": [
        {"name": "jump", "kind": "button", "bindings": [{"input": "Space"}, {"input": "GamepadSouth"}]}]}]});
    let files = [
        (
            "scripts/hears.ts",
            HEARS.replace("\"GamepadSouth\" as \"KeyW\"", "\"jump\" as \"KeyW\""),
        ),
        ("locales/en.ftl", ENGLISH.into()),
        ("locales/de.ftl", GERMAN.into()),
        ("input.json", input.to_string()),
    ];
    for (file, text) in files {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let project = Project(dir.path().into());
    let mut engine = Engine::with(|app| {
        app.insert_resource(project);
    });
    engine.call(json!({"do": "new_scene"}));
    Stage { engine, dir }
}

impl Stage {
    fn put(&mut self, parent: Option<Id>, components: Value) -> Id {
        let spawn = json!({"do": "spawn", "parent": parent, "components": components});
        match self.engine.call(spawn) {
            Reply::Spawned(id) => id,
            other => panic!("{other:?}"),
        }
    }

    fn set(&mut self, id: Id, component: &str, path: &str, value: Value) {
        self.engine.call(
            json!({"do": "set", "id": id, "component": component, "path": path, "value": value}),
        );
    }

    fn step(&mut self, hold: Value) {
        let mut hold = hold;
        hold["do"] = json!("hold");
        self.engine.call(hold);
        self.engine.call(json!({"do": "step", "ticks": 1}));
    }

    /// Down in one tick and up in the next.
    fn tap(&mut self, hold: Value) {
        self.step(hold);
        self.step(json!({}));
    }

    fn shown(&mut self) -> Interface {
        match self.engine.call(json!({"do": "interface"})) {
            Reply::Interface(interface) => interface,
            other => panic!("{other:?}"),
        }
    }

    fn of(&mut self, id: Id) -> ShownBox {
        let shown = self.shown();
        let found = shown.boxes.iter().find(|shown| shown.id == id);
        found
            .unwrap_or_else(|| panic!("{} in {shown:?}", id.0))
            .clone()
    }

    fn name(&mut self, id: Id) -> String {
        self.engine.get(id).name.unwrap()
    }

    /// Moves the pointer to the middle of a box.
    fn go_to(&mut self, id: Id) {
        let [left, top, right, bottom] = self.of(id).rect;
        self.engine
            .point((left + right) / 2.0, (top + bottom) / 2.0);
    }

    /// One that hears, and a menu of a button, a slider and a switch.
    fn menu(&mut self) -> Menu {
        let ear = self.put(
            None,
            json!({"Name": "", "Script": {"file": "scripts/hears.ts"}}),
        );
        let to = |signal: &str, function: &str| json!({"signal": signal, "target": ear, "function": function});
        let box_ = json!({"width": {"Pixels": 300}, "height": {"Pixels": 60}, "color": {"Srgba": {"red": 0.1, "green": 0.1, "blue": 0.1, "alpha": 1}}});
        let menu = self.put(
            None,
            json!({"Name": "menu", "Panel": {"at": "Middle", "gap": 30}, "Menu": {}, "Connections": [to("cancelled", "shut")]}),
        );
        let ids = [
            ("go", "Button", json!({}), "pressed"),
            ("loud", "Slider", json!({"value": 5, "to": 10, "step": 1}), "changed"),
            ("shadows", "Button", json!({"on": false}), "pressed"),
        ]
        .map(|(name, component, value, signal)| {
            self.put(
                Some(menu),
                json!({"Name": name, "Panel": box_, component: value, "Connections": [to(signal, "heard")]}),
            )
        });
        let [go, loud, shadows] = ids;
        Menu {
            ear,
            menu,
            go,
            loud,
            shadows,
        }
    }
}

struct Menu {
    ear: Id,
    menu: Id,
    go: Id,
    loud: Id,
    shadows: Id,
}

#[test]
fn boxes_lie_where_they_say() {
    let of =
        |width: u32, height: u32| json!({"width": {"Pixels": width}, "height": {"Pixels": height}});
    let and = |mut panel: Value, more: Value| {
        (panel.as_object_mut().unwrap()).extend(more.as_object().unwrap().clone());
        panel
    };
    let rows: [(Value, Vec<Value>, Vec<[i32; 4]>); 9] = [
        (
            and(of(300, 150), json!({"at": "Middle"})),
            vec![],
            vec![[540, 310, 740, 410]],
        ),
        (
            and(
                of(300, 150),
                json!({"at": "BottomRight", "offset": [-30, -30]}),
            ),
            vec![],
            vec![[1060, 600, 1260, 700]],
        ),
        (
            json!({"width": "Fill", "height": "Fill"}),
            vec![],
            vec![[0, 0, 1280, 720]],
        ),
        (
            json!({"at": "Top", "width": {"Part": 0.5}, "height": {"Pixels": 90}}),
            vec![],
            vec![[320, 0, 960, 60]],
        ),
        (
            and(of(300, 600), json!({"padding": [15, 30], "gap": 15})),
            vec![
                json!({"height": {"Pixels": 60}}),
                json!({"height": "Fill"}),
                json!({"height": {"Pixels": 60}}),
            ],
            vec![
                [0, 0, 200, 400],
                [10, 20, 190, 60],
                [10, 70, 190, 330],
                [10, 340, 190, 380],
            ],
        ),
        (
            and(
                of(600, 150),
                json!({"arrange": "Row", "spread": "Apart", "align": "Middle"}),
            ),
            vec![of(90, 60), of(90, 60)],
            vec![[0, 0, 400, 100], [0, 30, 60, 70], [340, 30, 400, 70]],
        ),
        (
            json!({"width": {"Pixels": 630}, "arrange": {"Grid": 2}, "gap": 30}),
            vec![json!({"height": {"Pixels": 60}}); 3],
            vec![
                [0, 0, 420, 100],
                [0, 0, 200, 40],
                [220, 0, 420, 40],
                [0, 60, 200, 100],
            ],
        ),
        (
            and(of(300, 300), json!({"arrange": "Over"})),
            vec![and(of(90, 90), json!({"at": "BottomRight"})), of(90, 90)],
            vec![[0, 0, 200, 200], [140, 140, 200, 200], [0, 0, 60, 60]],
        ),
        // The second one has the lower order.
        (
            json!({}),
            vec![and(of(90, 90), json!({"order": 1})), of(150, 30)],
            vec![[0, 0, 100, 80], [0, 0, 100, 20], [0, 20, 60, 80]],
        ),
    ];
    for (outer, inner, expected) in rows {
        let mut stage = stage();
        let top = stage.put(None, json!({"Panel": outer}));
        for (at, panel) in inner.into_iter().enumerate() {
            // The last one below an entity that is no box, which changes nothing.
            let parent = match at {
                2 => stage.put(Some(top), json!({})),
                _ => top,
            };
            stage.put(Some(parent), json!({"Panel": panel}));
        }
        stage.engine.enter(Mode::Paused);
        let shown = stage.shown().boxes;
        let rects: Vec<[i32; 4]> = (shown.iter())
            .map(|shown| shown.rect.map(|edge| edge as i32))
            .collect();
        assert_eq!(rects, expected, "{outer}");
    }
}

#[test]
fn wrong_boxes_are_refused() {
    let rows = [
        (json!({"Panel": {"gap": -1}}), "0 or more"),
        (json!({"Panel": {"arrange": {"Grid": 0}}}), "1 column"),
        (json!({"Panel": {"picture": "a.bmp"}}), "png"),
        (
            json!({"Panel": {"picture": "a.png"}}),
            "there is no file a.png",
        ),
        (json!({"Label": {"font": "../a.ttf"}}), "ttf"),
        (json!({"Label": {"size": 0}}), "from 1"),
        (json!({"Bar": {"full": 0}}), "above 0"),
        (json!({"Slider": {"from": 2}}), "below to"),
    ];
    let mut stage = stage();
    for (components, why) in rows {
        let error = (stage.engine).refused(json!({"do": "spawn", "components": components}));
        assert!(error.to_string().contains(why), "{components}: {error}");
    }
}

#[test]
fn while_editing_the_chosen_one_is_seen() {
    let mut stage = stage();
    let one = stage.put(None, json!({"Panel": {}, "Visibility": "Hidden"}));
    let button = stage.put(Some(one), json!({"Button": {}}));
    stage.put(None, json!({"Panel": {}}));
    for (chosen, expected) in [
        (vec![], vec![]),
        (vec![one], vec![one, button]),
        (vec![button], vec![one, button]),
    ] {
        stage.engine.call(json!({"do": "select", "ids": chosen}));
        let shown = stage.shown();
        let ids: Vec<Id> = shown.boxes.iter().map(|shown| shown.id).collect();
        assert_eq!(ids, expected);
    }
    let error = (stage.engine).refused(json!({"do": "press", "id": button}));
    assert_eq!(error, CommandError::WrongMode(Mode::Edit));
}

#[test]
fn words_follow_what_they_tell_of_and_the_language() {
    let mut stage = stage();
    let player = stage.put(None, json!({"Name": "Ada", "PointLight": {"intensity": 1}}));
    let of = |entity: Id, component: &str, path: &str| json!({"Of": {"entity": entity, "component": component, "path": path}});
    let label = |label: Value| json!({"Label": label});
    let coins = json!({"coins": of(player, "PointLight", "intensity")});
    let rows = [
        (
            label(
                json!({"text": "{who}: {coins} {none}", "with": {"who": of(player, "Name", ""), "coins": {"Number": 2.5}}}),
            ),
            ["Ada: 2.5 {none}"; 2],
        ),
        (label(json!({"key": "start"})), ["Start", "Los geht’s"]),
        // German lacks it.
        (
            label(json!({"key": "coins", "with": coins})),
            ["One coin"; 2],
        ),
        (label(json!({"key": "none", "text": "None"})), ["None"; 2]),
        // From the nearest above that has one.
        (
            label(json!({"text": "{on}", "with": {"on": of(Id(0), "PointLight", "intensity")}})),
            ["1"; 2],
        ),
    ];
    let ids: Vec<Id> = (rows.iter())
        .map(|(label, _)| stage.put(Some(player), label.clone()))
        .collect();
    stage.engine.enter(Mode::Paused);
    for (at, language) in ["en", "de"].into_iter().enumerate() {
        stage
            .engine
            .call(json!({"do": "use_language", "language": language}));
        let shown = stage.shown();
        assert_eq!(shown.language.as_deref(), Some(language));
        for (id, (label, expected)) in ids.iter().zip(&rows) {
            let shown = shown.boxes.iter().find(|shown| shown.id == *id).unwrap();
            assert_eq!(shown.text.as_deref(), Some(expected[at]), "{label}");
        }
    }
    stage.set(player, "PointLight", "intensity", json!(3));
    assert_eq!(stage.of(ids[2]).text.as_deref(), Some("3 coins"));

    let shown = stage.shown();
    assert_eq!(shown.languages, ["de", "en"]);
    assert_eq!(
        shown.missing,
        [
            "locales/de.ftl lacks bye, coins, none",
            "locales/en.ftl lacks none"
        ]
    );
    // A file that is broken stays as it was, and says where.
    fs::write(
        stage.dir.path().join("locales/de.ftl"),
        "start = Auf\n\n\n= 3\n",
    )
    .unwrap();
    stage.engine.0.update();
    let shown = stage.shown();
    assert!(
        shown.missing[0].starts_with("locales/de.ftl: line 4"),
        "{shown:?}"
    );
    assert_eq!(stage.of(ids[1]).text.as_deref(), Some("Los geht’s"));
    fs::write(
        stage.dir.path().join("locales/de.ftl"),
        "start = Auf geht’s\n",
    )
    .unwrap();
    stage.engine.0.update();
    assert_eq!(stage.of(ids[1]).text.as_deref(), Some("Auf geht’s"));

    let error = (stage.engine).refused(json!({"do": "use_language", "language": "fr"}));
    assert!(error.to_string().contains("locales/fr.ftl"), "{error}");
    // It is the player's own, for the next engine too, and "de-AT" is content with "de".
    stage
        .engine
        .call(json!({"do": "use_language", "language": "de-AT"}));
    let own = fs::read_to_string(stage.dir.path().join("language.user.json")).unwrap();
    assert_eq!(own, r#"{"language":"de-AT"}"#);
    assert_eq!(stage.shown().language.as_deref(), Some("de"));
}

#[test]
fn only_what_a_player_sees_can_be_pressed() {
    let mut stage = stage();
    let ear = stage.put(
        None,
        json!({"Name": "", "Script": {"file": "scripts/hears.ts"}}),
    );
    let button = |more: Value| {
        let mut all = json!({"Name": "b", "Button": {}, "Connections": [{"signal": "pressed", "target": ear, "function": "heard"}]});
        (all.as_object_mut().unwrap()).extend(more.as_object().unwrap().clone());
        all
    };
    let free = stage.put(None, button(json!({})));
    let off = stage.put(None, button(json!({"Button": {"enabled": false}})));
    let hidden = stage.put(None, button(json!({"Visibility": "Hidden"})));
    stage.engine.enter(Mode::Paused);
    stage.engine.call(json!({"do": "press", "id": free}));
    for (id, why) in [(off, "not enabled"), (hidden, "not seen")] {
        let error = (stage.engine).refused(json!({"do": "press", "id": id}));
        assert!(error.to_string().contains(why), "{error}");
    }
    let menu = stage.put(None, json!({"Menu": {}}));
    let error = (stage.engine).refused(json!({"do": "press", "id": free}));
    assert!(
        error.to_string().contains(&format!("menu {}", menu.0)),
        "{error}"
    );
    stage.step(json!({}));
    assert_eq!(stage.name(ear), " b:null");
}

#[test]
fn keys_go_through_a_menu() {
    let mut stage = stage();
    let Menu {
        ear,
        menu,
        go,
        loud,
        shadows,
    } = stage.menu();
    stage.engine.enter(Mode::Paused);
    stage.step(json!({}));
    let shown = stage.shown();
    assert_eq!((shown.menu, shown.focus), (Some(menu), Some(go)));
    let rows = [
        ("ArrowUp", shadows),
        ("ArrowDown", go),
        ("Tab", loud),
        ("ArrowRight", loud),
        ("ArrowDown", shadows),
        ("Space", shadows),
        ("ArrowDown", go),
        ("Enter", go),
    ];
    for (key, expected) in rows {
        stage.tap(json!({"keys": [key]}));
        assert_eq!(stage.shown().focus, Some(expected), "{key}");
    }
    stage.tap(json!({"keys": ["ShiftLeft", "Tab"]}));
    assert_eq!(stage.shown().focus, Some(shadows));
    // The game heard nothing of the keys themselves.
    assert_eq!(stage.name(ear), " loud:6 shadows:true go:null");
    assert_eq!(stage.of(loud).value, Some(6.0));
    assert_eq!(stage.of(shadows).on, Some(true));

    // One that is held goes on after a while.
    stage.engine.call(json!({"do": "hold", "keys": ["Tab"]}));
    stage.engine.call(json!({"do": "step", "ticks": 24}));
    assert_eq!(stage.shown().focus, Some(go));
    stage.engine.call(json!({"do": "step", "ticks": 1}));
    assert_eq!(stage.shown().focus, Some(loud));

    // Escape is told of, and what the menu does then is its own.
    stage.step(json!({"keys": ["Escape"]}));
    stage.step(json!({}));
    let shown = stage.shown();
    assert_eq!((shown.menu, shown.focus), (None, None));
    stage.tap(json!({"keys": ["Enter"]}));
    assert!(stage.name(ear).ends_with(" blow"));
}

#[test]
fn a_gamepad_goes_through_a_menu_and_does_not_jump_out_of_it() {
    let mut stage = stage();
    let Menu {
        ear, menu, loud, ..
    } = stage.menu();
    // Down before the menu is there, so it presses nothing in it.
    let gamepad = stage.engine.gamepad();
    stage.set(menu, "Visibility", "", json!("Hidden"));
    stage.engine.enter(Mode::Paused);
    let send = |stage: &mut Stage, of, value| {
        stage.engine.send(button(gamepad, of, value));
        stage.engine.0.update();
        stage.step(json!({}));
    };
    send(&mut stage, South, 1.0);
    assert_eq!(stage.name(ear), " blow");
    stage.set(ear, "Name", "", json!(""));
    stage.set(menu, "Visibility", "", json!("Inherited"));
    stage.step(json!({}));
    assert_eq!(stage.name(ear), "");
    send(&mut stage, South, 0.0);
    send(&mut stage, South, 1.0);
    assert_eq!(stage.name(ear), " go:null");
    send(&mut stage, DPadDown, 1.0);
    assert_eq!(stage.shown().focus, Some(loud));
    // South is still down when the menu closes.
    send(&mut stage, East, 1.0);
    stage.step(json!({}));
    assert_eq!(stage.shown().menu, None);
    assert_eq!(stage.name(ear), " go:null");
    send(&mut stage, South, 0.0);
    send(&mut stage, South, 1.0);
    assert_eq!(stage.name(ear), " go:null blow");
}

#[test]
fn the_pointer_and_fingers_press_what_is_on_top() {
    let mut stage = stage();
    let Menu {
        ear,
        menu,
        go,
        loud,
        ..
    } = stage.menu();
    let click = |stage: &mut Stage| stage.tap(json!({"buttons": ["left"]}));
    // Without a menu they are there too, and beside them the game has the pointer.
    stage
        .engine
        .call(json!({"do": "remove", "id": menu, "components": ["Menu"]}));
    stage.engine.enter(Mode::Paused);
    stage.go_to(go);
    stage.step(json!({}));
    assert_eq!(stage.shown().focus, Some(go));
    click(&mut stage);
    assert_eq!(stage.name(ear), " go:null");
    // It went down elsewhere.
    stage.engine.point(5.0, 5.0);
    stage.step(json!({"buttons": ["left"]}));
    assert_eq!(stage.name(ear), " go:null blow");
    stage.go_to(go);
    stage.step(json!({}));
    assert_eq!(stage.name(ear), " go:null blow");
    // A quarter from the left.
    let [left, top, right, _] = stage.of(loud).rect;
    stage.engine.point(left + (right - left) / 4.0, top + 5.0);
    click(&mut stage);
    assert_eq!(stage.name(ear), " go:null blow loud:3");

    let [left, top, ..] = stage.of(go).rect;
    let at = vec2(left + 5.0, top + 5.0);
    let touch = |stage: &mut Stage, phase, at| {
        stage.engine.touch(phase, 1, at);
        stage.engine.0.update();
        stage.step(json!({}));
    };
    touch(&mut stage, Started, at);
    touch(&mut stage, Ended, at);
    assert_eq!(stage.name(ear), " go:null blow loud:3 go:null");
    touch(&mut stage, Started, at);
    touch(&mut stage, Moved, at + 50.0);
    touch(&mut stage, Ended, at + 50.0);
    assert_eq!(stage.name(ear), " go:null blow loud:3 go:null");

    // What lies over it is what is hit.
    let cover = stage.put(
        None,
        json!({"Panel": {"width": "Fill", "height": "Fill", "order": 5, "color": {"Srgba": {"red": 0, "green": 0, "blue": 0, "alpha": 1}}}}),
    );
    stage.go_to(go);
    click(&mut stage);
    assert!(stage.name(ear).ends_with(" blow"));
    assert_eq!(stage.shown().boxes.last().unwrap().id, cover);
}

#[test]
fn what_is_too_long_scrolls_to_the_focus() {
    let mut stage = stage();
    let menu = stage.put(
        None,
        json!({"Menu": {}, "Panel": {"height": {"Pixels": 300}, "scrolls": true}}),
    );
    let ids = [0; 6].map(|_| {
        stage.put(
            Some(menu),
            json!({"Panel": {"width": {"Pixels": 90}, "height": {"Pixels": 90}}, "Button": {}}),
        )
    });
    stage.engine.enter(Mode::Paused);
    stage.step(json!({}));
    let top = |stage: &mut Stage, at: usize| stage.of(ids[at]).rect[1];
    assert_eq!(top(&mut stage, 5), 300.0);
    // To the last one, whose lower edge is then that of the box.
    stage.tap(json!({"keys": ["ArrowUp"]}));
    assert_eq!(stage.shown().focus, Some(ids[5]));
    assert_eq!(top(&mut stage, 5), 140.0);
    stage.tap(json!({"keys": ["ArrowDown"]}));
    assert_eq!(top(&mut stage, 0), 0.0);
}

#[test]
fn a_menu_stops_the_game_if_it_says_so() {
    for (stops, falls) in [(false, true), (true, false)] {
        let mut stage = stage();
        let Menu { ear, menu, go, .. } = stage.menu();
        stage.set(menu, "Menu", "stops", json!(stops));
        let ball = stage.put(
            None,
            json!({"RigidBody": "Dynamic", "Solid": {"Of": {"Sphere": {"radius": 0.5}}}}),
        );
        stage.engine.enter(Mode::Paused);
        let before = stage.engine.get(ball);
        stage.engine.call(json!({"do": "press", "id": go}));
        stage.engine.call(json!({"do": "step", "ticks": 10}));
        assert_eq!(stage.engine.get(ball) != before, falls, "{stops}");
        assert_eq!(stage.engine.status().tick, if falls { 10 } else { 0 });
        // Signals are heard all the same.
        assert_eq!(stage.name(ear), " go:null");
        stage.step(json!({"keys": ["Escape"]}));
        stage.engine.call(json!({"do": "step", "ticks": 10}));
        assert_ne!(stage.engine.get(ball), before);
        assert_eq!(stage.engine.status().tick, if falls { 21 } else { 10 });
    }
}

#[test]
fn a_saved_game_has_its_menus_and_not_the_language() {
    let mut stage = stage();
    let Menu {
        ear,
        menu,
        loud,
        shadows,
        ..
    } = stage.menu();
    let scene = stage.dir.path().join("main.bsn");
    stage.engine.call(json!({"do": "save", "path": scene}));
    stage.engine.enter(Mode::Paused);
    stage.tap(json!({"keys": ["ArrowUp"]}));
    stage.tap(json!({"keys": ["Enter"]}));
    stage.tap(json!({"keys": ["ArrowUp"]}));
    stage.tap(json!({"keys": ["ArrowLeft"]}));
    stage.engine.call(json!({"do": "save_game", "name": "a"}));
    stage.engine.call(json!({"do": "stop"}));
    assert_eq!(stage.engine.get(loud).components["Slider"]["value"], 5.0);
    stage
        .engine
        .call(json!({"do": "use_language", "language": "de"}));
    stage.engine.call(json!({"do": "load_game", "name": "a"}));
    let shown = stage.shown();
    assert_eq!(shown.language.as_deref(), Some("de"));
    assert_eq!(shown.menu, Some(menu));
    assert_eq!(stage.of(loud).value, Some(4.0));
    assert_eq!(stage.of(shadows).on, Some(true));
    assert_eq!(stage.name(ear), " shadows:true loud:4");
}

#[test]
fn a_replay_presses_the_same_in_another_window() {
    let mut stage = stage();
    let Menu { ear, go, loud, .. } = stage.menu();
    let scene = stage.dir.path().join("main.bsn");
    stage.engine.call(json!({"do": "save", "path": scene}));
    let path = stage.dir.path().join("a.replay.jsonl");
    stage
        .engine
        .call(json!({"do": "use_language", "language": "de"}));
    stage.engine.call(json!({"do": "record", "path": path}));
    stage.engine.call(json!({"do": "play"}));
    for id in [go, loud] {
        stage.go_to(id);
        stage.engine.button(Pressed);
        stage.engine.button(Released);
    }
    stage.engine.0.update();
    for key in [KeyCode::Tab, KeyCode::Escape] {
        stage.engine.key(key, Pressed);
        stage.engine.0.update();
        stage.engine.key(key, Released);
        stage.engine.0.update();
    }
    // Chosen in the game, it is not the player's own.
    stage
        .engine
        .call(json!({"do": "use_language", "language": "en"}));
    let ended = stage.name(ear);
    assert!(ended.starts_with(" go:null"), "{ended}");
    stage.engine.call(json!({"do": "stop"}));
    assert_eq!(stage.shown().language.as_deref(), Some("de"));

    // Where nothing lies where it did.
    stage
        .engine
        .call(json!({"do": "use_language", "language": "en"}));
    let world = stage.engine.0.world_mut();
    let mut windows = world.query::<&mut Window>();
    (windows.single_mut(world).unwrap().resolution).set(400.0, 900.0);
    let Reply::Replayed(replayed) = stage.engine.call(json!({"do": "replay", "path": path})) else {
        panic!()
    };
    assert_eq!(replayed.same, Some(true), "{replayed:?}");
    assert_eq!(stage.name(ear), ended);
}

#[test]
fn in_an_instance_it_is_the_same() {
    let mut stage = stage();
    let hud = stage.put(
        None,
        json!({"Name": "hud", "Panel": {}, "PointLight": {"intensity": 7}}),
    );
    let light = |entity: Id| json!({"Of": {"entity": entity, "component": "PointLight", "path": "intensity"}});
    for text in ["a", "b", "c", "d", "e"] {
        stage.put(
            Some(hud),
            json!({"Label": {"text": format!("{text}{{n}}"), "with": {"n": light(hud)}}}),
        );
    }
    let file = stage.dir.path().join("hud.bsn");
    stage.engine.call(json!({"do": "save", "path": file}));
    stage.engine.call(json!({"do": "new_scene"}));
    stage.put(None, json!({"Instance": "hud.bsn"}));
    stage.engine.enter(Mode::Paused);
    let texts: Vec<_> = (stage.shown().boxes.into_iter())
        .filter_map(|shown| shown.text)
        .collect();
    assert_eq!(texts, ["a7", "b7", "c7", "d7", "e7"]);
}
