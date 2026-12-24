//! A game is the same on every count of threads, to the bit: a crowd, one at links, a pile of boxes, ragdolls and tails.

mod common;
#[path = "common/model.rs"]
mod model;
#[path = "common/person.rs"]
mod person;

use std::env;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::process::{Command, Stdio};

use bevy::prelude::GlobalTransform;
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool, TaskPoolBuilder};
use common::Engine;
use locus_engine::script::Project;
use model::{glb, put};
use serde_json::{Value, json};

/// For the test's own process, which is started once for each count, as a process has its pools only once.
const THREADS: &str = "LOCUS_TEST_THREADS";
/// More than there are cores is a count as any other.
const COUNTS: [usize; 5] = [1, 2, 4, 13, 28];

/// What is in the scene, and for how many ticks it is looked at.
type Scene = (&'static str, u32, fn(&mut Engine));
const SCENES: [Scene; 5] = [
    ("crowd", 300, crowd),
    ("links", 660, links),
    ("pile", 240, pile),
    ("ragdolls", 240, ragdolls),
    ("tails", 200, tails),
];

fn slab(size: [f32; 3], at: [f32; 3]) -> Value {
    json!({"Solid": {"Of": {"Cuboid": {"size": size}}}, "RigidBody": "Static", "Transform": {"translation": at}})
}

/// Two floors with a gap between them.
fn floors(engine: &mut Engine) {
    engine.spawn(slab([20.0, 1.0, 9.0], [0.0, -0.5, 5.5]));
    engine.spawn(slab([20.0, 1.0, 9.0], [0.0, -0.5, -5.5]));
    engine.spawn(json!({"Navmesh": {"size": [24, 12, 24]}}));
}

fn walker(engine: &mut Engine, [x, y, z]: [f32; 3], goal: [f32; 3]) {
    engine.spawn(json!({
        "Navigator": {"goal": {"Place": goal}},
        "Solid": {"Of": {"Capsule": {"radius": 0.3, "length": 1.2}}},
        "Transform": {"translation": [x, y + 0.9, z]},
    }));
}

/// Two rows, each to where the other is.
fn crowd(engine: &mut Engine) {
    floors(engine);
    let place = |at: usize, side: f32| [at as f32 - 4.5, 0.0, 5.5 + side * 3.5];
    for at in 0..10 {
        for side in [-1.0, 1.0] {
            walker(engine, place(at, side), place(at, -side));
        }
    }
}

/// Over the gap, some by a jump and some by a plank, from both ends.
fn links(engine: &mut Engine) {
    floors(engine);
    let mut plank = slab([1.2, 1.0, 2.0], [4.0, -0.5, 0.0]);
    plank["RigidBody"] = json!("Kinematic");
    engine.spawn(plank);
    for (by, x) in [("Jump", 0.0), ("Walk", 4.0)] {
        engine.spawn(json!({"NavLink": {"to": [0, 0, -2.8], "by": by}, "Transform": {"translation": [x, 0, 1.4]}}));
    }
    for at in 0..16 {
        let side = if at % 4 == 3 { -1.0 } else { 1.0 };
        let x = (at / 2) as f32 * 1.5 - 5.0;
        let place = |side: f32| [x, 0.0, side * (4.0 + (at % 2) as f32)];
        walker(engine, place(side), place(-side));
    }
}

/// Boxes that fall onto each other, and balls among them.
fn pile(engine: &mut Engine) {
    engine.spawn(slab([40.0, 1.0, 40.0], [0.0, -0.5, 0.0]));
    for at in 0..240 {
        let [x, y, z] = [at % 6, at / 36, (at / 6) % 6].map(|part| part as f32);
        // None is quite over another.
        let lean = (at % 7) as f32 * 0.03;
        let size = 0.5 + (at % 5) as f32 * 0.06;
        let shape = match at % 4 {
            0 => json!({"Sphere": {"radius": size / 2.0}}),
            _ => json!({"Cuboid": {"size": [size, 0.5, size]}}),
        };
        engine.spawn(json!({
            "Solid": {"Of": shape}, "RigidBody": "Dynamic",
            "Transform": {"translation": [x * 0.8 + lean, 0.4 + y * 0.8, z * 0.8 - lean]},
        }));
    }
}

fn ragdolls(engine: &mut Engine) {
    engine.spawn(slab([40.0, 1.0, 40.0], [0.0, -0.5, 0.0]));
    for at in 0..12 {
        let place = [(at % 3) as f32 * 0.5, 0.3 + at as f32 * 0.4, 0.0];
        engine.spawn(json!({
            "Model": "person.glb", "Ragdoll": {"state": "Limp"},
            "Transform": {"translation": place},
        }));
    }
}

fn tails(engine: &mut Engine) {
    for at in 0..40 {
        let chain = json!({"bone": "One"});
        engine.spawn(json!({
            "Model": "animal.glb", "Jiggle": {"chains": [chain]},
            "Transform": {"translation": [at, 0, 0], "rotation": [0, 0.38268343, 0, 0.9238795]},
        }));
    }
}

fn animal() -> Vec<u8> {
    glb(
        json!([
            {"name": "Rump", "translation": [0, 2, 0], "children": [1]},
            {"name": "One", "children": [2]},
            {"name": "Two", "translation": [0, 0, 0.2], "children": [3]},
            {"name": "Three", "translation": [0, 0, 0.2]},
        ]),
        json!({}),
    )
}

/// All places there are, whatever the order in which they are kept.
fn places(engine: &mut Engine) -> u64 {
    let world = engine.0.world_mut();
    let mut places = world.query::<&GlobalTransform>();
    let mut places: Vec<[u32; 12]> = (places.iter(world))
        .map(|place| place.affine().to_cols_array().map(f32::to_bits))
        .collect();
    places.sort_unstable();
    let mut hasher = DefaultHasher::new();
    places.hash(&mut hasher);
    hasher.finish()
}

/// Plays all scenes with so many threads, and prints what each tick came to.
fn play(threads: usize) {
    let pool = || TaskPoolBuilder::new().num_threads(threads).build();
    ComputeTaskPool::get_or_init(pool);
    AsyncComputeTaskPool::get_or_init(pool);
    IoTaskPool::get_or_init(pool);
    let rayon = rayon::ThreadPoolBuilder::new().num_threads(threads);
    rayon.build_global().unwrap();
    for (name, ticks, scene) in SCENES {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "person.glb", &person::person());
        put(dir.path(), "animal.glb", &animal());
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(dir.path().into()));
        engine.call(json!({"do": "new_scene"}));
        scene(&mut engine);
        engine.call(json!({"do": "pause"}));
        for tick in 1..=ticks {
            engine.call(json!({"do": "step", "ticks": 1}));
            println!("\n{name}, tick {tick}: {:016x}", places(&mut engine));
        }
    }
}

#[test]
fn a_game_is_the_same_on_every_count_of_threads() {
    if let Ok(threads) = env::var(THREADS) {
        return play(threads.parse().unwrap());
    }
    let own = env::current_exe().unwrap();
    let runs = COUNTS.map(|threads| {
        let mut run = Command::new(&own);
        run.args([
            "--exact",
            "a_game_is_the_same_on_every_count_of_threads",
            "--nocapture",
        ])
        .env(THREADS, threads.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        let done = run.output().unwrap();
        assert!(done.status.success(), "{threads} threads: {}", done.status);
        String::from_utf8(done.stdout).unwrap()
    });
    let mut wrong = Vec::new();
    for (name, ticks, _) in SCENES {
        let start = format!("{name}, ");
        let of = |run: &str| -> Vec<String> {
            let lines = run.lines().filter(|line| line.starts_with(&start));
            lines.map(str::to_owned).collect()
        };
        let one = of(&runs[0]);
        assert_eq!(one.len(), ticks as usize, "{name}");
        // It moves, or there would be nothing to compare.
        assert_ne!(
            one[0].split(": ").nth(1),
            one[60].split(": ").nth(1),
            "{name}"
        );
        for (threads, run) in COUNTS.iter().zip(&runs) {
            let this = of(run);
            if let Some(at) = one.iter().zip(&this).position(|(one, this)| one != this) {
                wrong.push(format!(
                    "{name} with {threads} threads from tick {} on",
                    at + 1
                ));
            }
            assert_eq!(this.len(), one.len(), "{name} with {threads} threads");
        }
    }
    assert!(wrong.is_empty(), "other than with one thread: {wrong:#?}");
}
