//! Runs real script files in a headless Bevy app: reload, failures, and that both hosts behave the
//! same. Each update is exactly one fixed tick.

use bevy::{prelude::*, time::TimeUpdateStrategy};
use locus_scripting::{At, ScriptError, ScriptEvent, ScriptLog, ScriptPlugin, Stage};
use std::{fs, path::PathBuf, thread, time::Duration};

#[derive(Component, Reflect, Default)]
#[reflect(Component, Default)]
struct Enemy;

/// Safety net against a hang; compiling the first Rust script can take a minute.
const PATIENCE: Duration = Duration::from_secs(600);

struct Game {
    app: App,
    script: PathBuf,
}

impl Game {
    fn new(file: &str, source: &str) -> Self {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let script = folder.join(file);
        fs::write(&script, source).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(ScriptPlugin(vec![script.clone()]))
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
            .register_type::<Enemy>()
            .register_type::<Transform>();
        app.world_mut()
            .spawn_batch((0..3).map(|i| (Enemy, Transform::from_xyz(0.0, i as f32, 0.0))));
        // Bevy's first update has no time step yet.
        app.update();
        Self { app, script }
    }

    fn edit(&self, source: &str) {
        fs::write(&self.script, source).unwrap();
    }

    /// Updates until the script loads or fails. What it said stays in the log.
    fn outcome(&mut self) -> Result<(), ScriptError> {
        for _ in 0..PATIENCE.as_millis() {
            self.app.update();
            let log = &mut self.app.world_mut().resource_mut::<ScriptLog>().0;
            if let Some(at) = log
                .iter()
                .position(|event| !matches!(event, ScriptEvent::Said(..)))
            {
                match log.remove(at) {
                    ScriptEvent::Failed(error) => return Err(error),
                    _ => return Ok(()),
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("the script neither loaded nor failed");
    }

    fn log(&mut self) -> Vec<ScriptEvent> {
        std::mem::take(&mut self.app.world_mut().resource_mut::<ScriptLog>().0)
    }

    fn enemies(&mut self) -> Vec<(Entity, Vec3)> {
        let world = self.app.world_mut();
        let mut all: Vec<_> = world
            .query_filtered::<(Entity, &Transform), With<Enemy>>()
            .iter(world)
            .map(|(entity, t)| (entity, t.translation))
            .collect();
        all.sort_by_key(|(entity, _)| *entity);
        all
    }

    /// How far each enemy moves along X in one update.
    fn step(&mut self) -> Vec<f32> {
        let before = self.enemies();
        self.app.update();
        self.enemies()
            .iter()
            .zip(before)
            .map(|(now, before)| now.1.x - before.1.x)
            .collect()
    }
}

/// A script that moves every enemy along X by `STEP` each tick.
fn walker(language: &str, step: u32) -> String {
    let source = match language {
        "ts" => {
            r#"import { query, getTransform, setTransform } from "locus:script/ecs@0.1.0";
const STEP: number = $STEP;
export function tick(_dt: number): void {
  for (const enemy of query(["Enemy"])) {
    const t = getTransform(enemy);
    t.translation.x += STEP;
    setTransform(enemy, t);
  }
}
"#
        }
        "rs" => {
            r#"use script_sdk::ecs;
const STEP: f32 = $STEP as f32;
fn tick(_dt: f32) {
    for enemy in ecs::query(&["Enemy".to_owned()]).unwrap() {
        let mut t = ecs::get_transform(enemy).unwrap();
        t.translation.x += STEP;
        ecs::set_transform(enemy, t).unwrap();
    }
}
script_sdk::script!(tick);
"#
        }
        other => panic!("no walker in {other}"),
    };
    source.replace("$STEP", &step.to_string())
}

#[test]
fn an_edit_changes_behaviour_and_keeps_entities() {
    for language in ["ts", "rs"] {
        let mut game = Game::new(&format!("reload.{language}"), &walker(language, 1));
        game.outcome().unwrap();
        assert_eq!(game.step(), [1.0; 3], "{language}");
        let before = game.enemies();

        game.edit(&walker(language, 10));
        game.outcome().unwrap();
        assert_eq!(game.step(), [10.0; 3], "{language}");
        for (now, before) in game.enemies().iter().zip(before) {
            assert_eq!(now.0, before.0, "{language}: same entity");
            assert!(
                now.1.x > before.1.x && now.1.y == before.1.y,
                "{language}: state carried over"
            );
        }
    }
}

const IMPORT: &str = "import { query } from 'locus:script/ecs@0.1.0';\n";

#[test]
fn a_broken_edit_is_reported_and_the_engine_runs_on() {
    // No column: the engine notices these wherever it next checks, so only the line is certain.
    let line = |line, column| At::Line { line, column };
    let query = |body: &str| format!("{IMPORT}{body}");
    let rust =
        |body: &str| format!("fn tick(_dt: f32) {{\n    {body}\n}}\nscript_sdk::script!(tick);\n");
    #[rustfmt::skip]
    let cases = [
        ("syntax", "ts", "export function tick(dt: number) {\n  const = 1;\n}".into(), Stage::Compile, line(2, Some(9)), ""),
        ("enum", "ts", "\nenum A { B }\nexport function tick() {}".into(), Stage::Compile, line(2, Some(1)), "enum"),
        ("no_tick", "ts", "export const tock = 1;".into(), Stage::Load, At::Unknown, "does not export tick"),
        ("top_throw", "ts", "const a = 1;\nthrow new Error('boom');\nexport function tick() {}".into(), Stage::Load, line(2, Some(7)), "boom"),
        ("bad_import", "ts", "import 'nowhere';\nexport function tick() {}".into(), Stage::Load, At::Unknown, "nowhere"),
        ("too_early", "ts", query("query(['Enemy']);\nexport function tick() {}"), Stage::Load, line(2, Some(1)), "only be called inside tick"),
        ("throw", "ts", "export function tick() {\n  throw new Error('boom');\n}".into(), Stage::Tick, line(2, Some(3)), "boom"),
        ("type_error", "ts", "export function tick() { hit(null); }\nfunction hit(e: any) { e.health -= 1; }".into(), Stage::Tick, line(2, Some(24)), "TypeError"),
        ("wit_error", "ts", query("export function tick() { query(['Nobody']); }"), Stage::Tick, line(2, Some(26)), "unknown-component"),
        ("rejection", "ts", "export async function tick() { throw new Error('late'); }".into(), Stage::Tick, line(1, Some(38)), "late"),
        ("overflow", "ts", "export function tick() { tick(); }".into(), Stage::Tick, line(1, None), "RangeError"),
        ("endless", "ts", "export function tick() {\n  for (;;) {}\n}".into(), Stage::Tick, line(2, None), "ran for more than"),
        ("endless_load", "ts", "for (;;) {}\nexport function tick() {}".into(), Stage::Load, line(1, None), "ran for more than"),
        ("types", "rs", rust("let _: u32 = \"no\";"), Stage::Compile, line(2, Some(18)), "mismatched types"),
        ("panic", "rs", rust("panic!(\"boom\");"), Stage::Tick, line(2, Some(5)), "unreachable"),
        ("bounds", "rs", rust("let v = std::hint::black_box(vec![0u8]);\n    drop(v[3]);"), Stage::Tick, line(3, Some(11)), "unreachable"),
        ("wit_error", "rs", rust("script_sdk::ecs::query(&[\"Nobody\".to_owned()]).unwrap();"), Stage::Tick, line(2, Some(52)), "unreachable"),
        ("endless", "rs", rust("let mut n = 0u64;\n    while std::hint::black_box(n) < u64::MAX {\n        n = n * 3 % 7;\n    }"), Stage::Tick, line(3, None), "ran for more than"),
        ("no_export", "rs", "pub fn tock() {}".into(), Stage::Load, At::Unknown, "no export `tick`"),
    ];
    for (name, language, source, stage, at, message) in cases {
        let name = format!("bad_{name}.{language}");
        let mut game = Game::new(&name, &walker(language, 1));
        game.outcome().unwrap();
        let entities = game.enemies().len();

        game.edit(&source);
        if stage == Stage::Tick {
            game.outcome().unwrap();
        }
        let mut error = game.outcome().expect_err(&name);
        if let (At::Line { column, .. }, At::Line { column: None, .. }) = (&mut error.at, &at) {
            *column = None;
        }
        assert_eq!((error.stage, &error.at), (stage, &at), "{name}: {error}");
        assert!(error.message.contains(message), "{name}: {error}");
        assert_eq!(error.script, game.script, "{name}");

        // A version that never started leaves the old one running; one that failed in tick stops.
        let step = if stage == Stage::Tick { 0.0 } else { 1.0 };
        assert_eq!(game.step(), [step; 3], "{name}");
        assert_eq!(game.enemies().len(), entities, "{name}");
        let again = game
            .log()
            .iter()
            .any(|event| matches!(event, ScriptEvent::Failed(_)));
        assert!(!again, "{name}: reported once");

        game.edit(&walker(language, 2));
        game.outcome().unwrap();
        assert_eq!(game.step(), [2.0; 3], "{name}: recovers");
    }
}

/// The same script in both languages: every function, and every error the interface names.
const TOUR: [(&str, &str); 2] = [
    (
        "tour.ts",
        r#"import * as ecs from "locus:script/ecs@0.1.0";
import { log, type Level } from "locus:script/logging@0.1.0";
let done = false;
function attempt(name: string, run: () => unknown): void {
  try { run(); log("info", name + " ok"); }
  catch (e) { log("warn", name + " " + (e as { payload: ecs.EcsError }).payload); }
}
export function tick(dt: number): void {
  if (done) return;
  done = true;
  log("error", "dt " + dt);
  const v = (x: number) => ({ x, y: 0, z: 0 });
  const at = { translation: v(5), rotation: { ...v(0), w: 1 }, scale: { x: 1, y: 2, z: 3 } };
  const made = ecs.spawn(["Enemy"], at);
  log("info", "enemies " + ecs.query(["Enemy", "Transform"]).length);
  log("info", "scale z " + ecs.getTransform(made).scale.z);
  ecs.setTransform(made, { ...at, translation: v(6) });
  const one = BigUint64Array.of(made);
  const floats = ecs.readTransforms(one);
  log("info", "floats " + floats.join());
  floats[0] = 7;
  ecs.writeTransforms(one, floats);
  log("info", "x " + ecs.getTransform(made).translation.x);
  attempt("short write", () => ecs.writeTransforms(one, new Float32Array(3)));
  attempt("spawn", () => ecs.spawn(["Enemy", "Nobody"], at));
  attempt("query", () => ecs.query(["Nobody"]));
  attempt("despawn", () => ecs.despawn(made));
  attempt("despawn", () => ecs.despawn(made));
  attempt("get", () => ecs.getTransform(made));
  attempt("set", () => ecs.setTransform(made, at));
  attempt("read", () => ecs.readTransforms(one));
  log("info", "enemies " + ecs.query(["Enemy"]).length);
}
"#,
    ),
    (
        "tour.rs",
        r#"use script_sdk::{ecs::{self, EcsError, Quat, Transform, Vec3}, logging::{Level, log}};
use std::sync::atomic::{AtomicBool, Ordering};
static DONE: AtomicBool = AtomicBool::new(false);
fn attempt<T>(name: &str, result: Result<T, EcsError>) {
    match result {
        Ok(_) => log(Level::Info, &format!("{name} ok")),
        Err(error) => log(Level::Warn, &format!("{name} {}", error.name())),
    }
}
fn info(text: String) { log(Level::Info, &text) }
fn tick(dt: f32) {
    if DONE.swap(true, Ordering::Relaxed) { return; }
    log(Level::Error, &format!("dt {dt}"));
    let v = |x| Vec3 { x, y: 0.0, z: 0.0 };
    let at = Transform { translation: v(5.0), rotation: Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 }, scale: Vec3 { x: 1.0, y: 2.0, z: 3.0 } };
    let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let made = ecs::spawn(&names(&["Enemy"]), at).unwrap();
    info(format!("enemies {}", ecs::query(&names(&["Enemy", "Transform"])).unwrap().len()));
    info(format!("scale z {}", ecs::get_transform(made).unwrap().scale.z));
    ecs::set_transform(made, Transform { translation: v(6.0), ..at }).unwrap();
    let mut floats = ecs::read_transforms(&[made]).unwrap();
    info(format!("floats {}", floats.iter().map(f32::to_string).collect::<Vec<_>>().join(",")));
    floats[0] = 7.0;
    ecs::write_transforms(&[made], &floats).unwrap();
    info(format!("x {}", ecs::get_transform(made).unwrap().translation.x));
    attempt("short write", ecs::write_transforms(&[made], &[0.0; 3]));
    attempt("spawn", ecs::spawn(&names(&["Enemy", "Nobody"]), at));
    attempt("query", ecs::query(&names(&["Nobody"])));
    attempt("despawn", ecs::despawn(made));
    attempt("despawn", ecs::despawn(made));
    attempt("get", ecs::get_transform(made));
    attempt("set", ecs::set_transform(made, at));
    attempt("read", ecs::read_transforms(&[made]));
    info(format!("enemies {}", ecs::query(&names(&["Enemy"])).unwrap().len()));
}
script_sdk::script!(tick);
"#,
    ),
];

#[test]
fn both_hosts_implement_the_whole_interface() {
    for (file, source) in TOUR {
        let mut game = Game::new(file, source);
        game.outcome().unwrap();
        game.app.update();
        let said: Vec<_> = game
            .log()
            .into_iter()
            .filter_map(|event| match event {
                ScriptEvent::Said(_, level, text) => {
                    Some(format!("{level:?} {text}").replace("Level::", ""))
                }
                _ => None,
            })
            .collect();
        let expected = [
            "Error dt 0.015625",
            "Info enemies 4",
            "Info scale z 3",
            "Info floats 6,0,0,0,0,0,1,1,2,3",
            "Info x 7",
            "Warn short write wrong-length",
            "Warn spawn unknown-component",
            "Warn query unknown-component",
            "Info despawn ok",
            "Warn despawn no-such-entity",
            "Warn get no-such-entity",
            "Warn set no-such-entity",
            "Warn read no-such-entity",
            "Info enemies 3",
        ];
        assert_eq!(said, expected, "{file}");
    }
}
