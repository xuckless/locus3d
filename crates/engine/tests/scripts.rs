//! Script files in a real engine: every function in both languages, reload, failures, and playtests that repeat.

mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{Engine, command};
use locus_engine::execute::Inbox;
use locus_engine::instance::inner_id;
use locus_engine::script::{Project, typings};
use locus_engine::server::Server;
use locus_protocol::{Client, CommandError, Event, Id, Level, Mode, Reply, Script, ScriptState};
use serde_json::{Value, json};
use tempfile::{NamedTempFile, TempDir};

/// Only so that a test that would hang fails instead.
const PATIENCE: Duration = Duration::from_secs(300);

const INPUT: &str = r#"{"contexts": [
    {"name": "walking", "actions": [
        {"name": "move", "kind": "axis2"}, {"name": "lean", "kind": "axis"}, {"name": "jump", "kind": "button"}]},
    {"name": "menu", "active": false, "actions": [
        {"name": "confirm", "kind": "button", "bindings": [{"input": "KeyW"}]}]}
]}"#;

/// Writes a file at once, as other tests may read it too.
fn whole(project: &Path, file: &str, text: &str) {
    let mut new = NamedTempFile::new_in(project).unwrap();
    new.write_all(text.as_bytes()).unwrap();
    new.persist(project.join(file)).unwrap();
}

struct Game {
    engine: Engine,
    project: PathBuf,
    news: Receiver<Event>,
    _client: Client,
    _dir: TempDir,
}

impl Game {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // One for all tests, as every project builds the crates that Rust scripts need for itself. Each test has files of
        // its own names.
        let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("project");
        fs::create_dir_all(project.join("scripts")).unwrap();
        whole(&project, "input.json", INPUT);
        let mut engine = Engine::with(|app| {
            app.insert_resource(Project(project.clone()));
            let inbox = app.world().resource::<Inbox>().clone();
            app.insert_resource(Server::open(&dir.path().join("sock"), inbox).unwrap());
        });
        let (client, news) = Client::connect(&dir.path().join("sock")).unwrap();
        // The engine tells its news to those it knows, and it knows one that it has answered.
        let asking = thread::spawn(move || {
            client.call(command(json!({"do": "status"}))).unwrap();
            client
        });
        while !asking.is_finished() {
            engine.0.update();
        }
        let client = asking.join().unwrap();
        Self {
            engine,
            project,
            news,
            _client: client,
            _dir: dir,
        }
    }

    fn write(&self, file: &str, source: &str) {
        whole(&self.project, file, source);
    }

    fn call(&mut self, json: Value) -> Reply {
        self.engine.call(json)
    }

    fn scripts(&mut self) -> Vec<Script> {
        match self.call(json!({"do": "scripts"})) {
            Reply::Scripts(scripts) => scripts,
            other => panic!("{other:?}"),
        }
    }

    fn step(&mut self, ticks: u32) {
        self.call(json!({"do": "step", "ticks": ticks}));
    }

    fn x(&mut self, id: Id) -> f64 {
        let place = &self.engine.get(id).components["Transform"]["translation"];
        place[0].as_f64().unwrap()
    }

    /// The next lines that scripts say, as many as asked for.
    fn said(&mut self, count: usize) -> Vec<(Level, String, String)> {
        self.said_by("scripts/", count)
    }

    fn said_by(&mut self, who: &str, count: usize) -> Vec<(Level, String, String)> {
        let start = Instant::now();
        let mut said = Vec::new();
        while said.len() < count {
            assert!(start.elapsed() < PATIENCE, "only {said:?}");
            self.engine.0.update();
            // Not for long, as what is to come may take more frames.
            if let Ok(Event::Log(log)) = self.news.recv_timeout(Duration::from_millis(10))
                && log.from.starts_with(who)
            {
                said.push((log.level, log.from, log.text));
            }
        }
        said
    }
}

/// A script that moves its entities along X by STEP each tick.
fn walker(language: &str, step: i32) -> String {
    let source = match language {
        "ts" => {
            r#"import { get, set, type Id } from "locus";
const STEP: number = $STEP;
export function tick(mine: Id[], _dt: number): void {
  for (const id of mine) {
    const [x, y, z] = get(id, "Transform")!.translation;
    set(id, "Transform", { translation: [x + STEP, y, z] });
  }
}
"#
        }
        "rs" => {
            r#"use locus_script::{Id, Vec3, get, json, set};
const STEP: f32 = $STEP as f32;
#[derive(serde::Deserialize)]
struct Transform { translation: Vec3 }
fn tick(mine: &[Id], _dt: f32) {
    for id in mine {
        let (x, y, z) = get::<Transform>(*id, "Transform").unwrap().unwrap().translation;
        set(*id, "Transform", json!({"translation": [x + STEP, y, z]})).unwrap();
    }
}
locus_script::script!(tick);
"#
        }
        other => panic!("no walker in {other}"),
    };
    source.replace("$STEP", &step.to_string())
}

/// Every function, and what goes wrong with each. Entity 0 is a floor, 1 a box in the air, 2 has the script.
const TOUR: [(&str, &str); 2] = [
    (
        "scripts/tour.ts",
        r#"import * as locus from "locus";
import type { Id } from "locus";
const ordered = (part: unknown) =>
  part instanceof Object && !Array.isArray(part) ? Object.fromEntries(Object.entries(part).sort()) : part;
const say = (...parts: unknown[]) => console.log(...parts.map(ordered));
function refused(run: () => unknown): void {
  try { run(); say("not refused"); } catch (error) { console.warn((error as Error).message); }
}
let ticks = 0;
export function tick(mine: Id[], dt: number): void {
  ticks += 1;
  if (ticks === 1) {
    say(mine, Math.round(dt * 1e6));
    say(locus.query(), locus.query("Shape"), locus.queryWithout(["Shape"], ["RigidBody", "Script"]));
    say(locus.get(2, "Name"), locus.get(2, "Shape"));
    locus.set(2, "Transform", { translation: [1, 2, 3] });
    say(locus.get(2, "Transform"));
    locus.add(2, { PointLight: { intensity: 5 }, Name: "Lamp" });
    say(locus.get(2, "PointLight")!.intensity, locus.get(2, "PointLight")!.range, locus.get(2, "Name"));
    locus.remove(2, "PointLight");
    say(locus.get(2, "PointLight"));
    const made = locus.spawn({ Shape: { Sphere: { radius: 2 } } }, 2);
    const plain = locus.spawn();
    say(made, plain, locus.query("Transform"));
    const numbers = locus.readTransforms([2, made]);
    say([...numbers]);
    numbers[10] = 7;
    locus.writeTransforms([2, made], numbers);
    say(locus.get(made, "Transform")!.translation);
    locus.despawn(plain);
    say(locus.query("Transform"));
    say(locus.down("KeyW"), locus.pressed("KeyW"), locus.released("KeyW"), locus.down("MouseLeft"), locus.down("KeyS"), locus.pointer());
    say(locus.velocity(1));
    locus.setVelocity(1, { linear: [0, 0, 3], angular: [0, 1, 0] });
    locus.push(1, [2, 0, 0]);
    say(locus.velocity(1));
    say(locus.cast([0, 20, 0], [0, -5, 0]));
    say(locus.cast([0, 20, 0], [0, -5, 0], { ignore: [1] }));
    say(locus.cast([0, 20, 0], [0, -5, 0], { reach: 3 }));
    say(locus.value("move" as never), locus.value("lean" as never), locus.value("jump" as never), locus.pressed("jump" as "KeyW"), locus.down("confirm" as "KeyW"));
    locus.useContext("menu" as never, true);
    locus.rumble(1, 0.5, 0.2);
    locus.emit(2, "rang", { loud: true });
    locus.emit(2, "rang", "again");
    locus.emit(2, "unheard");
    refused(() => locus.query("Shap" as "Shape"));
    refused(() => locus.get(99, "Shape"));
    refused(() => locus.set(2, "Shape", {}));
    refused(() => locus.set(2, "Transform", { translation: [1, 2] as unknown as locus.Vec3 }));
    refused(() => locus.add(2, { Shape: { Sphere: { radius: -1 } } }));
    refused(() => locus.remove(2, "Shape"));
    refused(() => locus.spawn({}, 99));
    refused(() => locus.despawn(99));
    refused(() => locus.readTransforms([99]));
    refused(() => locus.writeTransforms([2], new Float32Array(3)));
    refused(() => locus.writeTransforms([2], new Float32Array(10)));
    refused(() => locus.down("KeyWW" as "KeyW"));
    refused(() => locus.velocity(2));
    refused(() => locus.setVelocity(0, {}));
    refused(() => locus.push(0, [1, 0, 0]));
    refused(() => locus.cast([0, 0, 0], [0, 0, 0]));
    refused(() => locus.value("jmp" as never));
    refused(() => locus.useContext("driving" as never, true));
    refused(() => locus.emit(99, "rang"));
    refused(() => locus.burst("effects/dust.effect.json", [0, 0, 0], [0, 0, 0]));
    refused(() => locus.playSound("sounds/hit.wav", [0, 0, 0], { volume: 0.5 }));
    refused(() => locus.setVolume("Music", 2));
    refused(() => locus.animate(2, { speed: 1, strike: true }));
    refused(() => locus.ask(2, { text: "Who is there?", choices: ["a friend", "nobody"] }));
    locus.saveGame("tour", { level: 2 });
    refused(() => locus.saveGame("a/b"));
    refused(() => locus.loadGame("none"));
    refused(() => locus.deleteGame("none"));
    say(locus.savedGames().some((game) => game.name === "none"));
    say(locus.translate("start", { coins: 1 }) === "start");
    refused(() => locus.useLanguage("none"));
    console.error("one");
  } else if (ticks === 2) {
    say(locus.down("KeyW"), locus.pressed("KeyW"), locus.released("KeyW"), locus.down("MouseLeft"), locus.down("KeyS"), locus.pointer());
    say(locus.pressed("jump" as "KeyW"), locus.down("jump" as "KeyW"), locus.down("confirm" as "KeyW"));
  } else if (ticks === 3) {
    say(locus.down("KeyW"), locus.pressed("KeyW"), locus.released("KeyW"), locus.down("MouseLeft"), locus.down("KeyS"), locus.pointer());
    say(locus.released("jump" as "KeyW"), locus.value("move" as never));
  }
}
export function heard(self: Id, data: unknown, from: Id): void {
  say("heard", self, data, from);
}
"#,
    ),
    (
        "scripts/tour.rs",
        r#"use locus_script::*;
use std::sync::atomic::{AtomicU32, Ordering};
static TICKS: AtomicU32 = AtomicU32::new(0);
macro_rules! say { ($($part:expr),*) => { info!("{}", [$(text(&$part)),*].join(" ")) } }
/// As JavaScript writes it: whole numbers without a point.
fn plain(value: Value) -> Value {
    match value {
        Value::Number(n) if n.as_f64().is_some_and(|n| n.fract() == 0.0) => json!(n.as_f64().unwrap() as i64),
        Value::Array(items) => items.into_iter().map(plain).collect(),
        Value::Object(fields) => fields.into_iter().map(|(name, value)| (name, plain(value))).collect(),
        other => other,
    }
}
fn text(value: &impl serde::Serialize) -> String {
    match plain(json!(value)) { Value::String(text) => text, Value::Null => "undefined".into(), other => other.to_string() }
}
fn refused<T>(result: Result<T>) {
    match result { Ok(_) => info!("not refused"), Err(error) => warn!("{error}") }
}
fn whole(value: Option<Value>, field: &str) -> Value { value.unwrap()[field].clone() }
fn velocity_of(id: Id) -> Value {
    let v = velocity(id).unwrap();
    json!({"linear": v.linear, "angular": v.angular})
}
fn seen(hit: Result<Option<Hit>>) -> Value {
    hit.unwrap().map_or(Value::Null, |hit| {
        json!({"entity": hit.entity, "point": hit.point, "normal": hit.normal, "distance": hit.distance})
    })
}
const FAR: f32 = f32::INFINITY;
fn tick(mine: &[Id], dt: f32) {
    let ticks = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    let keys = || say!(down("KeyW").unwrap(), pressed("KeyW").unwrap(), released("KeyW").unwrap(),
        down("MouseLeft").unwrap(), down("KeyS").unwrap(), pointer().unwrap());
    if ticks == 2 || ticks == 3 { keys(); }
    if ticks == 2 { say!(pressed("jump").unwrap(), down("jump").unwrap(), down("confirm").unwrap()); }
    if ticks == 3 { say!(released("jump").unwrap(), value("move").unwrap()); }
    if ticks != 1 { return; }
    say!(mine, (dt * 1e6).round() as u32);
    say!(query(&[], &[]).unwrap(), query(&["Shape"], &[]).unwrap(), query(&["Shape"], &["RigidBody", "Script"]).unwrap());
    say!(get::<String>(2, "Name").unwrap(), get::<Value>(2, "Shape").unwrap());
    set(2, "Transform", json!({"translation": [1, 2, 3]})).unwrap();
    say!(get::<Value>(2, "Transform").unwrap());
    add(2, json!({"PointLight": {"intensity": 5}, "Name": "Lamp"})).unwrap();
    let light = || get::<Value>(2, "PointLight").unwrap();
    say!(whole(light(), "intensity"), whole(light(), "range"), get::<String>(2, "Name").unwrap());
    remove(2, &["PointLight"]).unwrap();
    say!(light());
    let made = spawn(json!({"Shape": {"Sphere": {"radius": 2}}}), Some(2)).unwrap();
    let plain = spawn(json!({}), None).unwrap();
    say!(made, plain, query(&["Transform"], &[]).unwrap());
    let mut numbers = read_transforms(&[2, made]).unwrap();
    say!(numbers);
    numbers[10] = 7.0;
    write_transforms(&[2, made], &numbers).unwrap();
    say!(whole(get(made, "Transform").unwrap(), "translation"));
    despawn(plain).unwrap();
    say!(query(&["Transform"], &[]).unwrap());
    keys();
    say!(velocity_of(1));
    set_velocity(1, Velocity { linear: (0.0, 0.0, 3.0), angular: (0.0, 1.0, 0.0) }).unwrap();
    push(1, (2.0, 0.0, 0.0)).unwrap();
    say!(velocity_of(1));
    let (above, below) = ((0.0, 20.0, 0.0), (0.0, -5.0, 0.0));
    say!(seen(cast(above, below, FAR, &[])));
    say!(seen(cast(above, below, FAR, &[1])));
    say!(seen(cast(above, below, 3.0, &[])));
    say!(value("move").unwrap(), value("lean").unwrap().0, value("jump").unwrap().0, pressed("jump").unwrap(), down("confirm").unwrap());
    use_context("menu", true).unwrap();
    rumble(1.0, 0.5, 0.2).unwrap();
    emit(2, "rang", json!({"loud": true})).unwrap();
    emit(2, "rang", "again").unwrap();
    emit(2, "unheard", ()).unwrap();
    refused(query(&["Shap"], &[]));
    refused(get::<Value>(99, "Shape"));
    refused(set(2, "Shape", json!({})));
    refused(set(2, "Transform", json!({"translation": [1, 2]})));
    refused(add(2, json!({"Shape": {"Sphere": {"radius": -1}}})));
    refused(remove(2, &["Shape"]));
    refused(spawn(json!({}), Some(99)));
    refused(despawn(99));
    refused(read_transforms(&[99]));
    refused(write_transforms(&[2], &[0.0; 3]));
    refused(write_transforms(&[2], &[0.0; 10]));
    refused(down("KeyWW"));
    refused(velocity(2));
    refused(set_velocity(0, Velocity { linear: (0.0, 0.0, 0.0), angular: (0.0, 0.0, 0.0) }));
    refused(push(0, (1.0, 0.0, 0.0)));
    refused(cast((0.0, 0.0, 0.0), (0.0, 0.0, 0.0), FAR, &[]));
    refused(value("jmp"));
    refused(use_context("driving", true));
    refused(emit(99, "rang", ()));
    refused(burst("effects/dust.effect.json", (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)));
    refused(play_sound("sounds/hit.wav", Some((0.0, 0.0, 0.0)), json!({"volume": 0.5})));
    refused(set_volume("Music", 2.0));
    refused(animate(2, &[("speed", 1.0), ("strike", 1.0)]));
    refused(ask(2, json!({"text": "Who is there?", "choices": ["a friend", "nobody"]})));
    save_game("tour", json!({"level": 2})).unwrap();
    refused(save_game("a/b", ()));
    refused(load_game("none"));
    refused(delete_game("none"));
    say!(saved_games().unwrap().iter().any(|game| game["name"] == "none"));
    say!(translate("start", json!({"coins": 1})).unwrap() == "start");
    refused(use_language(Some("none")));
    error!("one");
}
fn heard(this: Id, data: Value, from: Id) {
    say!("heard", this, data, from);
}
locus_script::script!(tick, heard);
"#,
    ),
];

#[test]
fn both_languages_have_every_function() {
    let mut all = Vec::new();
    for (file, source) in TOUR {
        let mut game = Game::new();
        game.write(file, source);
        game.engine.spawn(json!({"Shape": {"Plane": {"size": [50, 50]}}, "RigidBody": "Static", "Solid": "AsSeen"}));
        game.engine.spawn(json!({"Shape": {}, "RigidBody": "Dynamic", "Solid": "AsSeen", "Transform": {"translation": [0, 10, 0]}}));
        game.engine
            .spawn(json!({"Name": "Me", "Script": {"file": file}, "Connections": [{"signal": "rang", "target": 2, "function": "heard"}]}));
        game.call(json!({"do": "pause"}));
        game.call(json!({"do": "hold", "keys": ["KeyW"], "buttons": ["left"], "pointer": [3, -2], "actions": {"move": [0, 1], "lean": -0.5, "jump": 1}}));
        game.step(2);
        game.call(json!({"do": "hold", "keys": ["KeyS"]}));
        game.step(1);
        let said = game.said(54);
        assert!(said.iter().all(|(_, from, _)| from == file));
        all.push(
            said.into_iter()
                .map(|(level, _, text)| format!("{level:?} {text}"))
                .collect::<Vec<_>>(),
        );
        assert_eq!(game.scripts()[0].state, ScriptState::Running);
    }
    let bad = "the value does not fit:";
    let expected = [
        "Info [2] 16667",
        "Info [0,1,2] [0,1] []",
        "Info Me undefined",
        r#"Info {"rotation":[0,0,0,1],"scale":[1,1,1],"translation":[1,2,3]}"#,
        "Info 5 20 Lamp",
        "Info undefined",
        "Info 1000000000 1000000001 [0,1,2,1000000000,1000000001]",
        "Info [1,2,3,0,0,0,1,1,1,1,0,0,0,0,0,0,1,1,1,1]",
        "Info [7,0,0]",
        "Info [0,1,2,1000000000]",
        "Info true true false true false [3,-2]",
        r#"Info {"angular":[0,0,0],"linear":[0,0,0]}"#,
        r#"Info {"angular":[0,1,0],"linear":[2,0,3]}"#,
        r#"Info {"distance":9.5,"entity":1,"normal":[0,1,0],"point":[0,10.5,0]}"#,
        r#"Info {"distance":20,"entity":0,"normal":[0,1,0],"point":[0,0,0]}"#,
        "Info undefined",
        "Info [0,1] -0.5 1 true false",
        r#"Warn there is no component type "Shap" that can be edited; close to it: ["Shape", "Hair", "Shots"]"#,
        "Warn there is no entity 99",
        "Warn the entity has no Shape",
        &format!(
            r#"Warn {bad} invalid length 2, expected a sequence of 3 f32 values; expected something like {{"translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0]}}"#
        ),
        &format!(
            r#"Warn {bad} sizes must be above zero; expected something like {{"Cuboid":{{"size":[1.0,1.0,1.0]}}}}"#
        ),
        "Warn the entity has no Shape",
        "Warn there is no entity 99",
        "Warn there is no entity 99",
        "Warn there is no entity 99",
        "Warn a Transform is 10 numbers; these entities take 10, not 3",
        "Warn the Transform of entity 2: a rotation can't be zero",
        &format!(
            r#"Warn {bad} there is no key "KeyWW"; close to it: ["KeyW", "KeyA", "KeyB"]; keys are named by place, such as "KeyW" or "Space"; the project's actions are ["confirm", "jump", "lean", "move"]"#
        ),
        "Warn entity 2 has no RigidBody; only bodies have a velocity",
        "Warn entity 0 has a Static RigidBody; a velocity takes a Dynamic or Kinematic one",
        "Warn entity 0 has a Static RigidBody; a push takes a Dynamic one",
        "Warn the direction can't be zero; [0, -1, 0] is down",
        &format!(
            r#"Warn {bad} there is no action "jmp"; close to it: ["jump"]; the project's are in input.json"#
        ),
        &format!(
            r#"Warn {bad} there is no context "driving"; close to it: ["walking"]; the project's are in input.json"#
        ),
        "Warn there is no entity 99",
        &format!("Warn {bad} the direction can't be zero; [0, 1, 0] is up"),
        &format!("Warn {bad} there is no file sounds/hit.wav; the project's sounds are []"),
        &format!("Warn {bad} a volume is from 0 to 1"),
        "Warn the entity has no AnimationGraph",
        "Warn the entity has no Persona",
        &format!(
            r#"Warn {bad} a saved game has a name of letters, digits, spaces, - and _, such as "slot 1""#
        ),
        r#"Warn file: there is no saved game "none"; `saved_games` lists them"#,
        r#"Warn file: there is no saved game "none"; `saved_games` lists them"#,
        "Info false",
        "Info true",
        &format!("Warn {bad} there is no locales/none.ftl; there are []"),
        "Error one",
        r#"Info heard 2 {"loud":true} 2"#,
        "Info heard 2 again 2",
        "Info true false false true false [3,-2]",
        "Info false true true",
        "Info false false true false true [0,0]",
        "Info true [0,0]",
    ];
    for said in all {
        assert_eq!(said.len(), expected.len());
        for (line, expected) in said.iter().zip(expected) {
            assert_eq!(line, expected);
        }
    }
}

#[test]
fn a_changed_file_takes_over_while_playing_and_while_paused() {
    for language in ["ts", "rs"] {
        let mut game = Game::new();
        let file = format!("scripts/reload.{language}");
        game.write(&file, &walker(language, 1));
        let id = game.engine.spawn(json!({"Script": {"file": file}}));
        game.call(json!({"do": "pause"}));
        game.step(2);
        assert_eq!(game.x(id), 2.0, "{language}");
        game.write(&file, &walker(language, 10));
        // Waits for the new version.
        assert_eq!(game.scripts()[0].state, ScriptState::Running);
        game.step(1);
        assert_eq!(game.x(id), 12.0, "{language}: the world goes on as it was");

        game.call(json!({"do": "play"}));
        game.write(&file, &walker(language, -1000));
        while game.x(id) > 0.0 {}
        game.call(json!({"do": "stop"}));
        assert_eq!(game.x(id), 0.0, "{language}");
        assert!(game.said(2).iter().all(|(level, from, text)| {
            (*level, from, text.as_str()) == (Level::Info, &file, "reloaded")
        }));
    }
}

/// What a script imports is part of it: a change of any of it takes over, and a mistake is placed where it is.
#[test]
fn a_script_imports_files_of_the_project() {
    let mut game = Game::new();
    for directory in ["scripts/shared", "data"] {
        fs::create_dir_all(game.project.join(directory)).unwrap();
    }
    let script = r#"import { get, set, type Id } from "locus";
import type { Step } from "./shared/rules.ts";
import { step } from "./shared/rules.ts";
export function tick(mine: Id[]): void {
  const by: Step = step();
  for (const id of mine) {
    const [x, y, z] = get(id, "Transform")!.translation;
    set(id, "Transform", { translation: [x + by, y, z] });
  }
}
"#;
    // They import each other, which must end.
    let rules = |times: i32| {
        format!(
            "import pace from \"../../data/pace.json\";\nimport {{ TIMES }} from \"./times.js\";\nexport type Step = number;\nexport const step = (): Step => pace.step * TIMES * {times};\n"
        )
    };
    game.write("scripts/uses.ts", script);
    game.write("scripts/shared/rules.ts", &rules(1));
    game.write(
        "scripts/shared/times.js",
        "import { step } from \"./rules.ts\";\nexport const TIMES = 1;\n",
    );
    game.write("data/pace.json", r#"{"step": 1}"#);
    let id = game
        .engine
        .spawn(json!({"Script": {"file": "scripts/uses.ts"}}));
    game.call(json!({"do": "pause"}));
    game.step(2);
    assert_eq!(game.x(id), 2.0, "{:?}", game.scripts());
    game.call(json!({"do": "play"}));

    for (file, text, way) in [
        ("data/pace.json", r#"{"step": -1000}"#.to_owned(), -1.0),
        ("scripts/shared/rules.ts", rules(-1), 1.0),
    ] {
        game.write(file, &text);
        let start = Instant::now();
        loop {
            let before = game.x(id);
            if (game.x(id) - before) * way > 500.0 {
                break;
            }
            assert!(start.elapsed() < PATIENCE, "{file} never took over");
        }
    }
    game.call(json!({"do": "stop"}));

    let rows = [
        (
            "scripts/shared/rules.ts",
            "export const step = () => {\n  throw new Error('boom');\n};\n",
            (2, 3),
            "boom",
        ),
        (
            "scripts/shared/rules.ts",
            "\nexport const = 1;\n",
            (2, 14),
            "",
        ),
        (
            "data/pace.json",
            "{\n  \"step\": }",
            (2, 11),
            "expected value",
        ),
    ];
    for (file, broken, (line, column), part) in rows {
        game.write("scripts/shared/rules.ts", &rules(1));
        game.write("data/pace.json", r#"{"step": 1}"#);
        game.write(file, broken);
        game.call(json!({"do": "pause"}));
        game.step(1);
        let found = game.scripts().remove(0);
        let error = found.error.as_ref().expect(file);
        assert_eq!(found.at.as_deref(), Some(file), "{error:?}");
        assert_eq!(
            (error.line, error.column),
            (Some(line), Some(column)),
            "{error:?}"
        );
        assert!(error.text.contains(part), "{error:?}");
        game.call(json!({"do": "stop"}));
    }
}

#[test]
fn a_behaviour_asks_functions_in_both_languages() {
    let sources = [
        (
            "ts",
            r#"import type { Id } from "locus";
export function tick(): void {}
export const plain = (): void => {};
export const wants = (_: Id, data: { with: number }): boolean => data.with === 3;
export const much = (): number => 0.75;
export const strike = (_: Id, data: { first: boolean }): boolean | "running" => data.first ? "running" : false;
"#,
        ),
        (
            "rs",
            r#"use locus_script::{Id, Value, json};
fn tick(_: &[Id], _: f32) {}
fn plain(_: Id, _: Value, _: Id) {}
fn wants(_: Id, data: Value, _: Id) -> bool { data["with"] == 3 }
fn much(_: Id, _: Value, _: Id) -> f32 { 0.75 }
fn strike(_: Id, data: Value, _: Id) -> Value {
    if data["first"] == true { json!("running") } else { json!(false) }
}
locus_script::script!(tick, plain, wants, much, strike);
"#,
        ),
    ];
    for (language, source) in sources {
        let mut game = Game::new();
        let file = format!("scripts/asked.{language}");
        game.write(&file, source);
        let tree = json!({"do": {"best": [{
            "name": "it", "score": [{"call": "much"}], "when": [{"call": "wants", "with": 3}],
            "all": [{"call": "plain"}, {"call": "strike"}]
        }]}});
        let behaviour = format!("asked_{language}.behaviour.json");
        game.write(&behaviour, &tree.to_string());
        let id = game
            .engine
            .spawn(json!({"Script": {"file": file}, "Behaviour": {"file": behaviour}}));
        game.call(json!({"do": "pause"}));
        for (score, expected) in [
            (
                0.75,
                vec![
                    "best Running",
                    "it Running",
                    "call plain Done",
                    "call strike Running",
                ],
            ),
            // What it is at counts more.
            (0.85, vec!["best Failed", "it Failed", "call strike Failed"]),
        ] {
            game.step(6);
            let thoughts = game.engine.get(id).components["Thoughts"].clone();
            let steps = thoughts["steps"].as_array().unwrap().iter();
            let steps: Vec<String> = steps
                .map(|step| format!("{} {}", step["what"], step["answer"]).replace('"', ""))
                .collect();
            assert_eq!(steps, expected, "{language}");
            assert_eq!(thoughts["steps"][1]["score"], json!(score), "{language}");
        }
    }
}

/// When a mistake shows.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    /// Already in Edit, where the script is built and started.
    Checked,
    /// When a tick runs into it.
    Ticking,
}

#[test]
fn a_broken_script_is_reported_and_the_engine_runs_on() {
    use Shows::*;
    let using = |body: &str| format!("import {{ query, get }} from 'locus';\n{body}");
    let rust = |body: &str| {
        format!(
            "fn tick(_: &[locus_script::Id], _: f32) {{\n    {body}\n}}\nlocus_script::script!(tick);\n"
        )
    };
    // The place is where the language says it is; without a column, only the line is certain.
    #[allow(clippy::type_complexity)]
    #[rustfmt::skip]
    let rows: Vec<(&str, &str, String, Shows, Option<u32>, Option<u32>, &str)> = vec![
        ("syntax", "ts", "export function tick() {\n  const = 1;\n}".into(), Checked, Some(2), Some(9), ""),
        ("enum", "ts", "\nenum A { B }\nexport function tick() {}".into(), Checked, Some(2), Some(1), "enum"),
        ("no_tick", "ts", "export const tock = 1;".into(), Checked, None, None, "exports no function `tick`"),
        ("top_throw", "ts", "const a = 1;\nthrow new Error('boom');\nexport function tick() {}".into(), Checked, Some(2), Some(7), "boom"),
        ("import", "ts", "\nimport './other.ts';\nexport function tick() {}".into(), Checked, Some(2), Some(8), "scripts/other.ts can't be read"),
        ("outside", "ts", "import '../../up.ts';\nexport function tick() {}".into(), Checked, Some(1), Some(8), "leads out of the project"),
        ("bare", "ts", "import 'lodash';\nexport function tick() {}".into(), Checked, Some(1), Some(8), "a script imports \"locus\""),
        ("short", "ts", "import './other';\nexport function tick() {}".into(), Checked, Some(1), Some(8), "write the whole name"),
        ("too_early", "ts", using("query();\nexport function tick() {}"), Checked, Some(2), Some(1), "only be called inside tick"),
        ("endless_load", "ts", "for (;;) {}\nexport function tick() {}".into(), Checked, Some(1), None, "ran for more than"),
        ("throw", "ts", "export function tick() {\n  throw new Error('boom');\n}".into(), Ticking, Some(2), Some(3), "boom"),
        ("type_error", "ts", "export function tick() { hit(null); }\nfunction hit(e: any) { e.health -= 1; }".into(), Ticking, Some(2), Some(24), "TypeError"),
        ("engine_error", "ts", using("export function tick() { get(99, 'Shape'); }"), Ticking, Some(2), Some(26), "there is no entity 99"),
        ("no_id", "ts", using("export function tick() { get('one' as any, 'Shape'); }"), Ticking, Some(2), Some(26), "expected an entity's id, not one"),
        ("rejection", "ts", "export async function tick() { throw new Error('late'); }".into(), Ticking, Some(1), Some(38), "late"),
        ("overflow", "ts", "export function tick() { tick(); }".into(), Ticking, Some(1), None, "RangeError"),
        ("endless", "ts", "export function tick() {\n  for (;;) {}\n}".into(), Ticking, Some(2), None, "ran for more than"),
        ("types", "rs", rust("let _: u32 = \"no\";"), Checked, Some(2), Some(18), "mismatched types"),
        ("no_script", "rs", "pub fn tock() {}".into(), Checked, None, None, "tick"),
        ("panic", "rs", rust("panic!(\"boom\");"), Ticking, Some(2), Some(5), "boom"),
        ("bounds", "rs", rust("let v = std::hint::black_box(vec![0u8]);\n    drop(v[3]);"), Ticking, Some(3), Some(11), "the len is 1 but the index is 3"),
        ("endless", "rs", rust("let mut n = 0u64;\n    while std::hint::black_box(n) < u64::MAX {\n        n = n * 3 % 7;\n    }"), Ticking, Some(3), None, "ran for more than"),
    ];
    for (name, language, source, shows, line, column, part) in rows {
        let what = format!("{name}.{language}");
        let file = format!("scripts/bad_{name}.{language}");
        let mut game = Game::new();
        game.write(&file, &source);
        let id = game.engine.spawn(json!({"Script": {"file": file}}));
        let mut found = game.scripts().remove(0);
        if shows == Ticking {
            assert_eq!(
                (found.state, found.error),
                (ScriptState::Ready, None),
                "{what}"
            );
            game.call(json!({"do": "pause"}));
            game.step(3);
            found = game.scripts().remove(0);
        }
        let check = |found: &Script| {
            assert_eq!((&found.file, &found.entities), (&file, &vec![id]), "{what}");
            let error = found.error.as_ref().expect(&what);
            assert_eq!(error.line, line, "{what}: {error:?}");
            assert!(
                column.is_none() || error.column == column,
                "{what}: {error:?}"
            );
            assert!(error.text.contains(part), "{what}: {error:?}");
        };
        assert_eq!(found.state, ScriptState::Failed, "{what}");
        check(&found);
        let (level, from, text) = game.said(1).remove(0);
        assert_eq!((level, &from), (Level::Error, &file), "{what}");
        let place = line.map_or(file.clone(), |line| format!("{file}:{line}:"));
        assert!(
            text.starts_with(&place) && text.contains(part),
            "{what}: {text}"
        );

        // The next good version runs, and a bad one after it leaves it running.
        game.call(json!({"do": "stop"}));
        game.write(&file, &walker(language, 1));
        assert_eq!(game.scripts()[0].state, ScriptState::Ready, "{what}");
        game.call(json!({"do": "pause"}));
        game.step(1);
        assert_eq!(game.x(id), 1.0, "{what}");
        game.write(&file, &source);
        let found = game.scripts().remove(0);
        assert_eq!(found.state, ScriptState::Running, "{what}");
        game.step(1);
        match shows {
            Checked => {
                check(&found);
                assert_eq!(game.x(id), 2.0, "{what}");
            }
            Ticking => {
                check(&game.scripts()[0]);
                assert_eq!(game.x(id), 1.0, "{what}");
            }
        }
    }
}

#[test]
fn scripts_in_each_mode() {
    let mut game = Game::new();
    for (file, step) in [("b", 1), ("a", 2)] {
        game.write(&format!("scripts/modes_{file}.ts"), &walker("ts", step));
    }
    let script = |file: &str| json!({"Script": {"file": format!("scripts/modes_{file}.ts")}});
    let ids: Vec<Id> = ["b", "a", "b"]
        .map(|file| game.engine.spawn(script(file)))
        .into();
    game.engine.spawn(json!({"Script": {}}));
    let missing = game.engine.spawn(script("missing"));
    let states = |game: &mut Game| -> Vec<(String, Vec<Id>, ScriptState)> {
        let scripts = game.scripts().into_iter();
        scripts
            .map(|script| (script.file, script.entities, script.state))
            .collect()
    };
    let expected = |state| {
        [
            ("scripts/modes_a.ts".to_owned(), vec![ids[1]], state),
            ("scripts/modes_b.ts".to_owned(), vec![ids[0], ids[2]], state),
            (
                "scripts/modes_missing.ts".to_owned(),
                vec![missing],
                ScriptState::Failed,
            ),
        ]
    };
    assert_eq!(states(&mut game), expected(ScriptState::Ready));
    let error = game.scripts().pop().unwrap().error.unwrap();
    assert!(error.text.contains("can't be read"), "{error:?}");
    for _ in 0..5 {
        game.engine.0.update();
    }
    let places = |game: &mut Game| [0, 1, 2].map(|index| game.x(ids[index]));
    assert_eq!(places(&mut game), [0.0; 3], "nothing runs in Edit");
    game.call(json!({"do": "pause"}));
    assert_eq!(
        states(&mut game),
        expected(ScriptState::Ready),
        "no tick has run"
    );
    game.step(3);
    assert_eq!(states(&mut game), expected(ScriptState::Running));
    assert_eq!(places(&mut game), [3.0, 6.0, 3.0]);
    game.call(json!({"do": "play"}));
    while game.x(ids[0]) < 6.0 {}
    game.call(json!({"do": "stop"}));
    assert_eq!(states(&mut game), expected(ScriptState::Ready));
    assert_eq!(places(&mut game), [0.0; 3]);

    // Out of use, it is no longer listed.
    game.call(json!({"do": "remove", "id": missing, "components": ["Script"]}));
    assert_eq!(game.scripts().len(), 2);
    for file in ["/etc/a.ts", "../a.ts", "scripts/a.py", "scripts"] {
        let error = game
            .engine
            .refused(json!({"do": "spawn", "components": {"Script": {"file": file}}}));
        assert!(
            matches!(&error, CommandError::BadValue(text) if text.contains("inside the project")),
            "{error}"
        );
    }
}

/// It makes others, whose script is not in the scene before, by chance and by the time.
const SPAWNER: &str = r#"import { spawn, get, set, query, type Id } from "locus";
let ticks = 0;
export function tick(mine: Id[]): void {
  ticks += 1;
  if (ticks % 5 !== 0) return;
  const at = [Math.random() * 4 - 2, 5 + Math.random(), new Date().getMilliseconds() / 1000] as [number, number, number];
  const body = { Shape: {}, Solid: "AsSeen", RigidBody: "Dynamic", Transform: { translation: at } } as const;
  spawn({ ...body, Script: { file: "scripts/repeat_made.ts" }, Name: String(Date.now()) });
}
"#;

#[test]
fn a_playtest_repeats_and_stop_takes_back_what_scripts_did() {
    let mut ends = Vec::new();
    let mut games = [Game::new(), Game::new()];
    for game in &mut games {
        game.write("scripts/repeat.ts", SPAWNER);
        game.write(
            "scripts/repeat_made.ts",
            &walker("ts", 1).replace("= 1", "= 0.01"),
        );
        game.engine.spawn(json!({"Shape": {"Plane": {"size": [50, 50]}}, "RigidBody": "Static", "Solid": "AsSeen"}));
        game.engine
            .spawn(json!({"Script": {"file": "scripts/repeat.ts"}}));
        let scene = game.engine.scene();
        for steps in [&[60][..], &[1, 9, 50]] {
            game.call(json!({"do": "pause"}));
            for ticks in steps {
                game.step(*ticks);
            }
            let end = game.engine.scene();
            assert_eq!(end.len(), scene.len() + 12);
            ends.push(end);
            game.call(json!({"do": "stop"}));
            assert_eq!(game.engine.scene(), scene);
        }
    }
    let name = |index: usize| ends[0][index].name.clone().unwrap();
    assert_ne!(name(2), name(3), "the time of the game moves");
    assert_ne!(
        ends[0][2].components["Transform"],
        ends[0][3].components["Transform"]
    );
    assert_eq!(ends[..2], ends[2..], "in another engine, ids too");
    assert_eq!(ends[0], ends[1], "and in a second game of the same engine");
}

/// A Rust script takes a while to build, so the Step surely has to wait.
#[test]
fn others_are_answered_while_a_step_waits_for_a_build() {
    let mut game = Game::new();
    // Another text than in an earlier run of this test, which cargo would remember.
    let source = format!("// {}\n{}", std::process::id(), walker("rs", 1));
    game.write("scripts/slow.rs", &source);
    let id = game
        .engine
        .spawn(json!({"Script": {"file": "scripts/slow.rs"}}));
    let answers = Arc::new(Mutex::new(Vec::new()));
    let asked = [
        (1, json!({"do": "pause"})),
        (1, json!({"do": "step", "ticks": 2})),
        (1, json!({"do": "status"})),
        (2, json!({"do": "status"})),
        (2, json!({"do": "query"})),
    ];
    for (client, json) in &asked {
        let answers = answers.clone();
        let (client, what) = (*client, json["do"].clone());
        let caller = Box::new(move |answer: Result<Reply, CommandError>| {
            let tick = match answer.unwrap() {
                Reply::Status(status) => Some(status.tick),
                _ => None,
            };
            answers.lock().unwrap().push((client, what, tick));
        });
        let inbox = game.engine.0.world().resource::<Inbox>();
        inbox.push(client, command(json.clone()), None, caller);
    }
    while answers.lock().unwrap().len() < asked.len() {
        game.engine.0.update();
    }
    let order = [
        (1, json!("pause"), None),
        (2, json!("status"), Some(0)),
        (2, json!("query"), None),
        (1, json!("step"), None),
        (1, json!("status"), Some(2)),
    ];
    assert_eq!(*answers.lock().unwrap(), order);
    assert_eq!(game.x(id), 2.0);

    // Playing, the clock stands still so long.
    game.call(json!({"do": "stop"}));
    game.write("scripts/slow.rs", &format!("// again\n{source}"));
    game.call(json!({"do": "play"}));
    let status = game.engine.status();
    assert_eq!((status.mode, status.tick), (Mode::Playing, 0));
    while game.engine.status().tick == 0 {}
    game.call(json!({"do": "pause"}));
    let ticks = game.engine.status().tick;
    assert_eq!(
        game.x(id),
        ticks as f64,
        "the script ran from the first tick on"
    );

    // A Stop ends the wait, and the Step hears why.
    game.call(json!({"do": "stop"}));
    game.write("scripts/slow.rs", &format!("// and again\n{source}"));
    game.call(json!({"do": "pause"}));
    let steps = Arc::new(Mutex::new(None));
    let heard = steps.clone();
    let caller = Box::new(move |answer| *heard.lock().unwrap() = Some(answer));
    let inbox = game.engine.0.world().resource::<Inbox>().clone();
    inbox.push(1, command(json!({"do": "step", "ticks": 1})), None, caller);
    game.call(json!({"do": "stop"}));
    game.engine.0.update();
    let answer = steps.lock().unwrap().take();
    assert_eq!(answer, Some(Err(CommandError::WrongMode(Mode::Edit))));
}

/// The example's typings are those of this engine. When this fails: `cargo run -p locus-engine -- --types` there.
#[test]
fn the_typings_in_the_example_are_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/runner");
    let mut engine = Engine::with(|app| {
        app.insert_resource(Project(example.clone()));
    });
    typings::write(engine.0.world_mut(), dir.path()).unwrap();
    for file in ["locus.d.ts", "tsconfig.json"] {
        let [made, kept] = [dir.path(), &example].map(|dir| fs::read_to_string(dir.join(file)));
        assert_eq!(made.unwrap(), kept.unwrap(), "{file}");
    }
}

/// Says what it hears, and passes some of it on.
const EAR: &str = r#"import { emit, spawn, type Id } from "locus";
export function tick(mine: Id[]): void {}
export function hear(self: Id, data: unknown, from: Id): void {
  console.log("hear", self, data ?? "nothing", from);
}
export function pass(self: Id, data: unknown, from: Id): void {
  console.log("pass", self, data ?? "nothing", from);
  emit(self, "passed", data);
}
export function make(self: Id): void {
  const made = spawn({
    Script: { file: "scripts/ear_made.ts" },
    Connections: [{ signal: "born", target: 0, function: "hear" }],
  });
  emit(made, "born", "it");
  emit(self, "made", made);
}
export function fail(): void {
  throw new Error("boom");
}
"#;

fn connections(rows: &[(&str, u64, &str)]) -> Value {
    let row = |(signal, target, function): &(&str, u64, &str)| json!({"signal": signal, "target": target, "function": function});
    rows.iter().map(row).collect()
}

impl Game {
    /// The text alone of what is said.
    fn heard(&mut self, count: usize) -> Vec<String> {
        let said = self.said(count).into_iter();
        said.map(|(_, _, text)| text).collect()
    }

    fn emit(&mut self, id: u64, signal: &str, data: Value) {
        self.call(json!({"do": "emit", "id": id, "signal": signal, "data": data}));
    }

    /// An entity that hears, and who hears it.
    fn ear(&mut self, rows: &[(&str, u64, &str)]) -> Id {
        self.write("scripts/ear.ts", EAR);
        (self.engine)
            .spawn(json!({"Script": {"file": "scripts/ear.ts"}, "Connections": connections(rows)}))
    }

    fn errors(&mut self) -> Vec<Option<String>> {
        let Reply::Connections(all) = self.call(json!({"do": "connections"})) else {
            panic!("connections answers with connections");
        };
        all.into_iter().map(|connection| connection.error).collect()
    }
}

#[test]
fn signals_are_delivered_in_order_within_the_tick() {
    let mut game = Game::new();
    game.write("scripts/ear_made.ts", EAR);
    game.ear(&[
        ("rang", 1, "pass"),
        ("rang", 0, "hear"),
        ("other", 0, "hear"),
        ("rang", 1, "make"),
    ]);
    game.ear(&[("passed", 0, "hear"), ("made", 0, "hear")]);
    let refused = json!({"do": "emit", "id": 0, "signal": "rang"});
    assert_eq!(
        game.engine.refused(refused),
        CommandError::WrongMode(Mode::Edit)
    );
    // Each game counts its own from the same id.
    let made = 1_000_000_000;
    for _ in 0..2 {
        game.call(json!({"do": "pause"}));
        game.emit(0, "rang", json!({"loud": [1]}));
        game.emit(1, "passed", json!(null));
        game.step(1);
        let expected = [
            r#"pass 1 {"loud":[1]} 0"#.to_owned(),
            r#"hear 0 {"loud":[1]} 0"#.into(),
            "hear 0 nothing 1".into(),
            r#"hear 0 {"loud":[1]} 1"#.into(),
            // Made with a connection of its own.
            format!("hear 0 it {made}"),
            format!("hear 0 {made} 1"),
        ];
        assert_eq!(game.heard(6), expected);
        assert_eq!(game.engine.status().tick, 1);
        // What was still in line is gone with the game.
        game.emit(0, "other", json!(1));
        game.call(json!({"do": "stop"}));
    }
    game.call(json!({"do": "pause"}));
    game.step(1);
    game.emit(0, "other", json!("last"));
    game.step(1);
    assert_eq!(game.heard(1), ["hear 0 last 0"]);
}

#[test]
fn the_engine_tells_of_touching_and_removing() {
    let mut game = Game::new();
    game.ear(&[]);
    let body = |kind: &str, height: f64, name: &str| {
        json!({
            "Name": name, "Shape": {}, "Solid": "AsSeen", "RigidBody": kind,
            "Transform": {"translation": [0, height, 0]},
            "Connections": connections(&[("touched", 0, "hear"), ("parted", 0, "hear"), ("removed", 0, "hear")]),
        })
    };
    game.engine.spawn(body("Static", 0.0, "Floor"));
    game.engine.spawn(body("Dynamic", 1.2, "Box"));
    game.call(json!({"do": "pause"}));
    game.step(120);
    assert_eq!(
        game.heard(2),
        ["hear 0 2 1", "hear 0 1 2"],
        "once, though it rests there"
    );
    let up = json!({"do": "set", "id": 2, "component": "Transform", "path": "translation.y", "value": 9});
    game.call(up);
    game.step(2);
    assert_eq!(game.heard(2), ["hear 0 2 1", "hear 0 1 2"], "parted");
    game.step(180);
    assert_eq!(game.heard(2), ["hear 0 2 1", "hear 0 1 2"], "touched again");
    game.call(json!({"do": "despawn", "id": 2}));
    game.step(1);
    let heard = game.heard(2);
    assert!(
        heard[0].starts_with("hear 0 {") && heard[0].contains(r#""Name":"Box""#),
        "{heard:?}"
    );
    assert_eq!(heard[1], "hear 0 2 1", "it parted from the floor by going");
    // Stop removes what the game has, and tells nobody.
    game.call(json!({"do": "stop"}));
    game.call(json!({"do": "despawn", "id": 2}));
    game.call(json!({"do": "pause"}));
    game.emit(1, "touched", json!("end"));
    game.step(1);
    assert_eq!(game.heard(1), ["hear 0 end 1"]);
}

#[test]
fn a_signal_that_goes_wrong_is_reported_and_the_game_goes_on() {
    let mut game = Game::new();
    game.write("scripts/mute.ts", "export const tick = 1;");
    game.ear(&[
        ("a", 0, "hear"),
        ("a", 99, "hear"),
        ("a", 1, "hear"),
        ("a", 0, "her"),
        ("a", 0, "tick"),
        ("a", 2, "hear"),
        ("a", 0, "hear"),
    ]);
    game.engine.spawn(json!({"Name": "No script"}));
    game.engine
        .spawn(json!({"Script": {"file": "scripts/mute.ts"}}));
    let has = r#"["fail", "hear", "make", "pass"]"#;
    let of = |name: &str| {
        Some(format!(
            "scripts/ear.ts exports no function {name:?} for signals; it has {has}"
        ))
    };
    let expected = [
        None,
        Some("there is no entity 99".to_owned()),
        Some("entity 1 has no Script".into()),
        of("her"),
        of("tick"),
        Some("scripts/mute.ts does not run; `scripts` says why".into()),
        None,
    ];
    assert_eq!(game.errors(), expected, "in Edit");
    game.call(json!({"do": "pause"}));
    for _ in 0..3 {
        game.emit(0, "a", json!(1));
        game.step(1);
    }
    assert_eq!(game.errors(), expected);
    let told = |game: &mut Game, count: usize| {
        let told = game.said_by("signals", count);
        assert!(told.iter().all(|(level, ..)| *level == Level::Error));
        told.into_iter().map(|(.., text)| text).collect()
    };
    let wrong: Vec<String> = told(&mut game, 5);
    for (text, error) in wrong.iter().zip(expected.iter().flatten()) {
        assert!(text.ends_with(error.as_str()), "{text}: {error}");
    }
    assert!(
        wrong[0].starts_with(r#""a" of entity 0 calls hear of entity 99: "#),
        "{wrong:?}"
    );

    // A loop ends, and says who is in it.
    game.call(json!({"do": "stop"}));
    game.call(json!({"do": "insert", "id": 0, "components": {"Connections": connections(&[("go", 3, "pass"), ("last", 0, "hear")])}}));
    game.ear(&[("passed", 4, "pass")]);
    game.ear(&[("passed", 3, "pass")]);
    game.call(json!({"do": "pause"}));
    game.emit(0, "go", json!(1));
    game.step(2);
    let text = told(&mut game, 1).remove(0);
    let one = r#""passed" of entity 3 calls pass of entity 4"#;
    let two = r#""passed" of entity 4 calls pass of entity 3"#;
    let ends = [
        format!("{one}, then {two}, then {one}"),
        format!("{two}, then {one}, then {two}"),
    ];
    assert!(
        ends.iter().any(|end| text.ends_with(&format!(": {end}"))),
        "{text}"
    );
    game.emit(0, "last", json!("on"));
    game.step(1);
    while game.heard(1) != ["hear 0 on 0"] {}

    // A function that throws stops its script, as a tick does.
    game.call(json!({"do": "stop"}));
    game.call(json!({"do": "insert", "id": 0, "components": {"Connections": connections(&[("a", 0, "fail"), ("a", 0, "hear")])}}));
    game.call(json!({"do": "pause"}));
    game.emit(0, "a", json!(1));
    game.step(2);
    let script = game.scripts().remove(0);
    let error = script.error.unwrap();
    assert_eq!((script.state, error.line), (ScriptState::Failed, Some(19)));
    assert!(error.text.contains("boom"));
}

/// A bell in a file of its own hears itself; the scene around hears it and calls into it.
#[test]
fn signals_go_into_instances_and_out_of_them() {
    let mut game = Game::new();
    let scenes = game.project.join("scenes");
    fs::create_dir_all(&scenes).unwrap();
    let path = |name: &str| scenes.join(name).to_str().unwrap().to_owned();
    game.ear(&[]);
    game.ear(&[("rang", 0, "pass"), ("rang", 1, "hear")]);
    game.call(json!({"do": "save", "path": path("bell.bsn")}));
    // A tower of one bell, so that there are two files to go through.
    game.call(json!({"do": "new_scene"}));
    let bell = game.engine.spawn(json!({"Instance": "scenes/bell.bsn"}));
    let tower_offset = bell.0;
    game.call(json!({"do": "save", "path": path("tower.bsn")}));
    game.call(json!({"do": "new_scene"}));
    let tower = game.engine.spawn(json!({"Instance": "scenes/tower.bsn"}));
    let inner = |id: u64| inner_id(tower, inner_id(Id(tower_offset), Id(id)));
    let (low, high) = (inner(0), inner(1));
    let me = game.ear(&[("rang", high.0, "hear")]);
    // The file's own connections, and one more that this scene adds.
    let to_me = connections(&[("rang", low.0, "pass"), ("rang", me.0, "hear")]);
    let shown = game.engine.get(high).components["Connections"].clone();
    assert_eq!(
        shown,
        connections(&[("rang", low.0, "pass"), ("rang", high.0, "hear")])
    );
    game.call(json!({"do": "insert", "id": high, "components": {"Connections": to_me}}));
    assert_eq!(game.errors(), [None, None, None]);
    game.call(json!({"do": "save", "path": path("world.bsn")}));
    game.call(json!({"do": "open", "path": path("world.bsn")}));
    game.call(json!({"do": "pause"}));
    game.emit(high.0, "rang", json!(1));
    game.emit(me.0, "rang", json!(2));
    game.step(1);
    let (low, high, me) = (low.0, high.0, me.0);
    let expected = [
        format!("pass {low} 1 {high}"),
        format!("hear {me} 1 {high}"),
        format!("hear {high} 2 {me}"),
    ];
    assert_eq!(game.heard(3), expected);
}

/// Some editors empty a file and then write it.
#[test]
fn a_file_that_is_being_saved_is_no_change_yet() {
    let mut game = Game::new();
    game.write("scripts/saved.ts", &walker("ts", 1));
    let id = (game.engine).spawn(json!({"Script": {"file": "scripts/saved.ts"}, "Transform": {}}));
    game.call(json!({"do": "pause"}));
    game.step(1);
    game.write("scripts/saved.ts", "");
    // This looks at the files too, in the same frame.
    let inbox = game.engine.0.world().resource::<Inbox>().clone();
    inbox.push(0, command(json!({"do": "scripts"})), None, Box::new(drop));
    game.engine.0.update();
    game.write("scripts/saved.ts", &walker("ts", 5));
    let said = game.said(1);
    assert_eq!((said[0].0, said[0].2.as_str()), (Level::Info, "reloaded"));

    // A new game waits for what was saved just before it.
    game.call(json!({"do": "stop"}));
    game.write("scripts/saved.ts", &walker("ts", 7));
    let commands = [json!({"do": "pause"}), json!({"do": "step", "ticks": 1})];
    for answer in game.engine.ask_all(commands.map(command).into()) {
        answer.unwrap();
    }
    assert_eq!(game.x(id), 7.0);
}
