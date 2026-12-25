//! Motion matching: a character that is only told where to go finds the actions for it, its feet stand still, and it is the
//! same in every run.

mod common;
#[path = "common/model.rs"]
mod model;
#[path = "common/person.rs"]
mod person;
#[path = "common/strider.rs"]
mod strider;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use bevy::math::{Affine3A, Quat, Vec3};
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{Entity, Id};
use model::put;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Stage {
    engine: Engine,
    dir: TempDir,
    hero: Id,
    model: Id,
}

fn engine(project: &Path) -> Engine {
    let mut engine = Engine::new();
    engine.0.insert_resource(Project(project.into()));
    engine
}

fn graph(more: Value) -> Value {
    let mut matching =
        json!({"actions": strider::names(), "loops": strider::LOOPS, "mirrored": true});
    let given = more.as_object().unwrap().clone();
    matching.as_object_mut().unwrap().extend(given);
    json!({"layers": [{"name": "body", "states": [{"name": "Move", "matching": matching}]}]})
}

impl Stage {
    /// A character that can walk and jog, on a plane, paused before its first tick.
    fn new(more: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "strider.glb", &strider::strider());
        fs::write(dir.path().join("graph.json"), graph(more).to_string()).unwrap();
        let mut engine = engine(dir.path());
        engine.spawn(json!({"Shape": {"Plane": {"size": [90, 90]}}, "Solid": "AsSeen", "RigidBody": "Static"}));
        let hero = engine.spawn(json!({"Character": {"speed": strider::JOG}, "Shape": {"Capsule": {"radius": 0.3, "length": 1}}, "Transform": {"translation": [0, 0.81, 0]}}));
        let model = engine.spawn(
            json!({"Model": "strider.glb", "AnimationGraph": {"file": "graph.json"}, "Feet": {}}),
        );
        engine.call(json!({"do": "reparent", "id": model, "parent": hero}));
        engine.call(json!({"do": "set", "id": model, "component": "Transform", "path": "translation", "value": [0, -0.81, 0]}));
        engine.call(json!({"do": "save", "path": dir.path().join("main.bsn")}));
        engine.call(json!({"do": "pause"}));
        Self {
            engine,
            dir,
            hero,
            model,
        }
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn go(&mut self, right: f32, ahead: f32) {
        let steer = json!({"Steer": {"go": [right, ahead]}});
        self.engine
            .call(json!({"do": "insert", "id": self.hero, "components": steer}));
    }

    fn state(&mut self) -> Value {
        self.engine.get(self.model).components["AnimationState"].clone()
    }

    /// Steers as told for so many ticks each, and looks at every tick.
    fn walk(&mut self, orders: &[(f32, f32, u32)]) -> Seen {
        let mut seen = Seen::default();
        for (right, ahead, ticks) in orders {
            self.go(*right, *ahead);
            for _ in 0..*ticks {
                self.step(1);
                let scene = self.engine.scene();
                seen.look(&scene, self.model);
            }
        }
        seen
    }
}

/// What there was to see of a figure, tick by tick.
#[derive(Default)]
struct Seen {
    actions: Vec<String>,
    jumps: u64,
    /// How a bone is turned below the one above it, at the last tick, and where the feet are.
    turned: BTreeMap<String, Quat>,
    feet: BTreeMap<String, (bool, Vec3)>,
    /// The most that a bone turned in a tick, in degrees, and that a foot slid that was down, in metres.
    most_turn: (f32, String),
    most_slide: (f32, String),
}

fn numbers<const N: usize>(list: &Value) -> [f32; N] {
    serde_json::from_value::<Vec<f32>>(list.clone())
        .unwrap()
        .try_into()
        .unwrap()
}

fn place(entity: &Entity) -> Affine3A {
    let place = &entity.components["Transform"];
    Affine3A::from_scale_rotation_translation(
        numbers(&place["scale"]).into(),
        Quat::from_array(numbers(&place["rotation"])),
        numbers(&place["translation"]).into(),
    )
}

impl Seen {
    fn look(&mut self, scene: &[Entity], model: Id) {
        let by_id: BTreeMap<Id, &Entity> = scene.iter().map(|entity| (entity.id, entity)).collect();
        let state = &by_id[&model].components["AnimationState"]["layers"][0]["playing"][0];
        let matched = &state["matched"];
        let action = matched["now"]["action"].as_str().unwrap().to_owned();
        self.jumps = matched["jumps"].as_u64().unwrap();
        let what = format!(
            "{} to {}, jump {}",
            action, matched["now"]["seconds"], self.jumps
        );
        if self.actions.last() != Some(&action) {
            self.actions.push(action);
        }
        for entity in scene {
            let Some(name) = (entity.name.as_deref()).filter(|name| name.starts_with("DEF-"))
            else {
                continue;
            };
            let turned = Quat::from_array(numbers(&entity.components["Transform"]["rotation"]));
            if let Some(before) = self.turned.insert(name.into(), turned) {
                let turn = before.angle_between(turned).to_degrees();
                if turn > self.most_turn.0 {
                    self.most_turn = (turn, format!("{name}: {what}"));
                }
            }
            let Some(is_down) = matched["down"][name].as_bool() else {
                continue;
            };
            let line = std::iter::successors(Some(entity), |entity| Some(by_id[&entity.parent?]));
            let whole = line.fold(Affine3A::IDENTITY, |below, entity| place(entity) * below);
            let at = Vec3::from(whole.translation);
            let before = self.feet.insert(name.into(), (is_down, at));
            if let Some((true, before)) = before
                && is_down
            {
                let slid = (at - before).with_y(0.0).length();
                if slid > self.most_slide.0 {
                    self.most_slide = (slid, format!("{name}: {what}"));
                }
            }
        }
    }
}

#[test]
fn it_finds_the_action_for_what_it_is_told() {
    let part = strider::WALK / strider::JOG;
    // What it is told and for how long, what it has to go through on the way, and with what it goes on at the end.
    let rows: [(&str, &[(f32, f32, u32)], &[&str], &str); 6] = [
        ("stand", &[(0.0, 0.0, 90)], &[], "Idle"),
        (
            "start",
            &[(0.0, 0.0, 60), (0.0, part, 240)],
            &["Start"],
            "Walk",
        ),
        (
            "stop",
            &[(0.0, part, 240), (0.0, 0.0, 240)],
            &["Walk", "Stop"],
            "Idle",
        ),
        (
            "turn about",
            &[(0.0, part, 240), (0.0, -part, 300)],
            &["Walk", "About"],
            "Walk",
        ),
        (
            "faster",
            &[(0.0, part, 240), (0.0, 1.0, 300)],
            &["Walk"],
            "Jog",
        ),
        (
            "slower",
            &[(0.0, 1.0, 240), (0.0, part, 300)],
            &["Jog"],
            "Walk",
        ),
    ];
    let mut wrong = Vec::new();
    for goes in ["Held", "Steered", "Animated"] {
        for (name, orders, through, ends) in rows {
            let mut stage = Stage::new(json!({"goes": goes}));
            let seen = stage.walk(orders);
            println!(
                "{goes} {name}: {:?} {} jumps, {:?}, {:?}",
                seen.actions, seen.jumps, seen.most_turn, seen.most_slide
            );
            let mut later = seen.actions.iter();
            let is_through = (through.iter()).all(|action| later.any(|seen| seen == action));
            if !is_through
                || seen.actions.last().unwrap() != ends
                || seen.most_turn.0 > 12.0
                || seen.most_slide.0 > 0.004
            {
                wrong.push(format!("{goes} {name}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_character_gets_where_it_is_steered() {
    for goes in ["Held", "Steered", "Animated"] {
        let mut stage = Stage::new(json!({"goes": goes}));
        stage.walk(&[(0.0, 1.0, 240), (1.0, 0.0, 240)]);
        let hero = stage.engine.get(stage.hero);
        let place = place(&hero);
        let at = Vec3::from(place.translation);
        let ahead = place.transform_vector3(Vec3::NEG_Z);
        // It looks to where it goes, and has gone some eight metres each way.
        assert!(ahead.x > 0.95, "{goes}: {ahead}");
        assert!((-9.5..-5.0).contains(&at.z), "{goes}: {at}");
        assert!((5.0..9.5).contains(&at.x), "{goes}: {at}");
        // The mesh is no farther from it than the leash allows.
        let state = stage.state();
        let away = &state["layers"][0]["playing"][0]["matched"]["away"];
        let away = Vec3::from(numbers::<3>(away)).length();
        assert!(away <= 0.1501, "{goes}: {away}");
    }
}

#[test]
fn it_is_the_same_in_every_run_and_goes_on_from_a_saved_game() {
    let run = |stage: &mut Stage| {
        stage.go(0.3, 1.0);
        stage.step(100);
        stage.go(-1.0, 0.0);
        stage.step(23);
    };
    let mut stage = Stage::new(json!({}));
    run(&mut stage);
    // In the middle of what is left of a jump.
    let state = stage.state();
    let past = &state["layers"][0]["playing"][0]["matched"]["past"];
    assert!(!past.as_array().unwrap().is_empty(), "{state}");
    stage
        .engine
        .call(json!({"do": "save_game", "name": "turning", "about": {}}));
    let saved = stage.engine.scene();
    stage.step(70);
    let later = stage.engine.scene();
    stage.engine.call(json!({"do": "stop"}));
    stage.engine.call(json!({"do": "pause"}));
    run(&mut stage);
    assert_eq!(stage.engine.scene(), saved, "a second run");
    stage.step(70);
    assert_eq!(stage.engine.scene(), later, "a second run, later");

    let mut other = engine(stage.dir.path());
    other.call(json!({"do": "open", "path": stage.dir.path().join("main.bsn")}));
    other.call(json!({"do": "load_game", "name": "turning"}));
    assert_eq!(other.scene(), saved, "loaded");
    other.call(json!({"do": "step", "ticks": 70}));
    assert_eq!(other.scene(), later, "loaded, later");
}

#[test]
fn a_mirror_makes_the_other_side_of_an_action() {
    // The only turn that was made is to the left.
    for (right, mirrored) in [(-1.0, false), (1.0, true)] {
        let mut stage = Stage::new(json!({"actions": ["Idle", "Turn"], "loops": ["Idle"]}));
        stage.step(30);
        stage.engine.call(json!({"do": "set", "id": stage.hero, "component": "Character", "path": "speed", "value": 0}));
        stage.go(right, 0.0);
        let mut seen = BTreeSet::new();
        for _ in 0..90 {
            stage.step(1);
            let now = stage.state()["layers"][0]["playing"][0]["matched"]["now"].clone();
            if now["action"] == "Turn" {
                seen.insert(now["mirrored"].as_bool().unwrap());
            }
        }
        assert_eq!(seen, BTreeSet::from([mirrored]), "to {right}");
    }
}

#[test]
fn a_matching_that_makes_no_sense_is_refused() {
    let mut stage = Stage::new(json!({}));
    stage.engine.call(json!({"do": "stop"}));
    let rows = [
        (json!({"actions": []}), "takes actions"),
        (
            json!({"actions": ["Hop"], "loops": []}),
            "no animation \"Hop\"",
        ),
        (json!({"loops": ["Hop"]}), "some of its actions"),
        (json!({"feet": ["Paw"]}), "no bone \"Paw\""),
        (json!({"hip": "Tail"}), "no bone \"Tail\""),
        (json!({"search_every": 0}), "1 tick or more"),
        (json!({"weights": {"facing": 1}}), "unknown field"),
        (json!({"blend": 0}), "more than 0"),
    ];
    let plays = json!({"do": "insert", "id": stage.model, "components": {"AnimationGraph": {"file": "wrong.json"}}});
    let mut refused = |graph: Value, reason: &str| {
        fs::write(stage.dir.path().join("wrong.json"), graph.to_string()).unwrap();
        let error = stage.engine.refused(plays.clone()).to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    };
    for (more, reason) in rows {
        refused(graph(more), reason);
    }
    let mut both = graph(json!({}));
    both["layers"][0]["states"][0]["actions"] = json!([{"action": "Walk"}]);
    refused(both, "in place of actions");
    let mut above = graph(json!({}));
    let arms = json!({"name": "arms", "states": above["layers"][0]["states"]});
    above["layers"].as_array_mut().unwrap().push(arms);
    refused(above, "only the first layer");
}
