//! Script files in a real engine: every function in both languages, reload, failures, and playtests that repeat.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Engine, command};
use locus_engine::execute::Inbox;
use locus_engine::script::{Project, typings};
use locus_engine::server::Server;
use locus_protocol::{
    Client, CommandError, Entity, Event, Id, Level, Mode, Reply, Script, ScriptState,
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Only so that a test that would hang fails instead.
const PATIENCE: Duration = Duration::from_secs(300);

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
        let engine = Engine::with(|app| {
            app.insert_resource(Project(project.clone()));
            let inbox = app.world().resource::<Inbox>().clone();
            app.insert_resource(Server::open(&dir.path().join("sock"), inbox).unwrap());
        });
        let (client, news) = Client::connect(&dir.path().join("sock")).unwrap();
        Self {
            engine,
            project,
            news,
            _client: client,
            _dir: dir,
        }
    }

    fn write(&self, file: &str, source: &str) {
        fs::write(self.project.join(file), source).unwrap();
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
        let mut said = Vec::new();
        while said.len() < count {
            self.engine.0.update();
            match self
                .news
                .recv_timeout(PATIENCE)
                .expect("the script said less")
            {
                Event::Log(log) if log.from.starts_with("scripts/") => {
                    said.push((log.level, log.from, log.text));
                }
                _ => {}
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
    console.error("one");
  } else if (ticks === 2) {
    say(locus.down("KeyW"), locus.pressed("KeyW"), locus.released("KeyW"), locus.down("MouseLeft"), locus.down("KeyS"), locus.pointer());
  } else if (ticks === 3) {
    say(locus.down("KeyW"), locus.pressed("KeyW"), locus.released("KeyW"), locus.down("MouseLeft"), locus.down("KeyS"), locus.pointer());
  }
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
    error!("one");
}
locus_script::script!(tick);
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
            .spawn(json!({"Name": "Me", "Script": {"file": file}}));
        game.call(json!({"do": "pause"}));
        game.call(json!({"do": "hold", "keys": ["KeyW"], "buttons": ["left"], "pointer": [3, -2]}));
        game.step(2);
        game.call(json!({"do": "hold", "keys": ["KeyS"]}));
        game.step(1);
        let said = game.said(35);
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
        "Info 3 4 [0,1,2,3,4]",
        "Info [1,2,3,0,0,0,1,1,1,1,0,0,0,0,0,0,1,1,1,1]",
        "Info [7,0,0]",
        "Info [0,1,2,3]",
        "Info true true false true false [3,-2]",
        r#"Info {"angular":[0,0,0],"linear":[0,0,0]}"#,
        r#"Info {"angular":[0,1,0],"linear":[2,0,3]}"#,
        r#"Info {"distance":9.5,"entity":1,"normal":[0,1,0],"point":[0,10.5,0]}"#,
        r#"Info {"distance":20,"entity":0,"normal":[0,1,0],"point":[0,0,0]}"#,
        "Info undefined",
        r#"Warn there is no component type "Shap" that can be edited; close to it: ["Shape", "Script"]"#,
        "Warn there is no entity 99",
        "Warn the entity has no Shape",
        &format!(
            r#"Warn {bad} invalid length 2, expected a sequence of 3 f32 values; expected something like {{"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0],"translation":[0.0,0.0,0.0]}}"#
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
            r#"Warn {bad} there is no key "KeyWW"; close to it: ["KeyW", "KeyA", "KeyB"]; keys are named by place, such as "KeyW" or "Space""#
        ),
        "Warn entity 2 has no RigidBody; only bodies have a velocity",
        "Warn entity 0 has a Static RigidBody; a velocity takes a Dynamic or Kinematic one",
        "Warn entity 0 has a Static RigidBody; a push takes a Dynamic one",
        "Warn the direction can't be zero; [0, -1, 0] is down",
        "Error one",
        "Info true false false true false [3,-2]",
        "Info false false true false true [0,0]",
    ];
    assert_eq!(all[0], expected);
    assert_eq!(all[1], expected);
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
        ("import", "ts", "import './other.ts';\nexport function tick() {}".into(), Checked, None, None, "a script is one file"),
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
    // An id is never used again, so a second game in the same engine gives new ones. All else is the same.
    let unnamed = |end: &[Entity]| -> Vec<_> {
        let entities = end.iter().cloned();
        (entities.map(|entity| Entity {
            id: Id(0),
            ..entity
        }))
        .collect()
    };
    assert_ne!(ends[0], ends[1]);
    assert_eq!(unnamed(&ends[0]), unnamed(&ends[1]));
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
    let engine = Engine::with(|_| {});
    typings::write(engine.0.world(), dir.path()).unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/runner");
    for file in ["locus.d.ts", "tsconfig.json"] {
        let [made, kept] = [dir.path(), &example].map(|dir| fs::read_to_string(dir.join(file)));
        assert_eq!(made.unwrap(), kept.unwrap(), "{file}");
    }
}
