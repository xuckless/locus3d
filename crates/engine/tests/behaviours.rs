//! What one does by its behaviour file: every kind of thing to do and condition, what is told of a wrong file, a guard that
//! goes its round and leaves it for whom it sees, and the same in every run.

mod common;

use std::fs;

use common::Engine;
use locus_engine::instance::inner_id;
use locus_engine::script::Project;
use locus_protocol::{DataFile, Id, Reply};
use serde_json::{Value, json};
use tempfile::TempDir;

const FILE: &str = "one.behaviour.json";
const SCRIPT: &str = r#"
import { get, set, type Id } from "locus";
export function tick(): void {}
export function strike(self: Id, data: { first: boolean; seconds: number; with: number }): boolean | "running" {
  if (data.first) set(self, "Name", get(self, "Name") + "!");
  return data.seconds >= data.with ? true : "running";
}
export const plain = (): void => {};
export const no = (): boolean => false;
export const yes = (): boolean => true;
export const much = (): number => 0.9;
export const odd = (): string => "maybe";
export function breaks(): void { throw new Error("on purpose"); }
"#;

struct Stage {
    engine: Engine,
    dir: TempDir,
}

impl Stage {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("one.ts"), SCRIPT).unwrap();
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(dir.path().into()));
        engine.call(json!({"do": "new_scene"}));
        Self { engine, dir }
    }

    fn write(&self, tree: &Value) {
        let text = serde_json::to_string_pretty(tree).unwrap();
        fs::write(self.dir.path().join(FILE), text).unwrap();
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn set(&mut self, id: Id, component: &str, path: &str, value: Value) {
        self.engine.call(
            json!({"do": "set", "id": id, "component": component, "path": path, "value": value}),
        );
    }

    fn part(&mut self, id: Id, component: &str) -> Value {
        self.engine.get(id).components[component].clone()
    }

    /// All that it was asked, such as "first Running, .wait Running".
    fn thinks(&mut self, id: Id) -> String {
        let thoughts = self.part(id, "Thoughts");
        let steps = thoughts["steps"].as_array().unwrap().iter().map(|step| {
            let depth = step["depth"].as_u64().unwrap() as usize;
            let text = |field: &str| step[field].as_str().unwrap().to_owned();
            format!("{}{} {}", ".".repeat(depth), text("what"), text("answer"))
        });
        steps.collect::<Vec<_>>().join(", ")
    }

    fn listed(&mut self) -> Vec<DataFile> {
        match self.engine.call(json!({"do": "behaviours"})) {
            Reply::Behaviours(all) => all,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn it_does_what_its_tree_says() {
    let value = |name: &str| json!([{"value": name}]);
    let wait = |name: &str, seconds: f32| json!({"name": name, "wait": seconds});
    // The tree, and what it thinks after so many ticks.
    let rows = [
        (
            json!({"first": [{"set": {"b": 1}, "when": [{"value": "a", "above": 5}]}, wait("rest", 9.0), wait("never", 1.0)]}),
            vec![(12, "first Running, .set Failed, .rest Running")],
        ),
        (
            json!({"all": [{"set": {"b": 1}}, wait("a while", 0.5), {"when": [{"value": "b", "above": 0}], "name": "end", "wait": 9}]}),
            vec![
                (6, "all Running, .set Done, .a while Running"),
                // It goes on where it was.
                (12, "all Running, .a while Running"),
                (24, "all Running, .end Running"),
            ],
        ),
        (
            json!({"all": [{"call": "no"}, wait("never", 1.0)]}),
            vec![(12, "all Failed, .call no Failed")],
        ),
        (
            json!({"best": [
                {"name": "low", "wait": 9, "score": value("a")},
                {"name": "high", "wait": 9, "score": [{"call": "much"}]},
                {"name": "none", "wait": 9, "score": [{"noticed": ""}]}
            ]}),
            vec![(12, "best Running, .high Running, .low Passed, .none Passed")],
        ),
        // Not so much better that it would be worth to change.
        (
            json!({"all": [{"best": [
                {"name": "one", "wait": 9, "score": value("a")},
                {"name": "two", "wait": 9, "score": [{"value": "c", "to": 2, "power": 2}]}
            ]}]}),
            vec![(
                12,
                "all Running, .best Running, ..one Running, ..two Passed",
            )],
        ),
        (
            json!({"first": [{"name": "slow", "wait": 9, "limit": 0.5, "rest": 60}, wait("then", 9.0)]}),
            vec![
                (12, "first Running, .slow Running"),
                (36, "first Running, .slow Failed, .then Running"),
                (12, "first Running, .slow Failed, .then Running"),
            ],
        ),
        (
            json!({"all": [{"call": "strike", "with": 0.5}, {"call": "plain"}, wait("then", 9.0)]}),
            vec![
                (12, "all Running, .call strike Running"),
                (36, "all Running, .then Running"),
            ],
        ),
        (
            json!({"first": [
                {"name": "a", "wait": 9, "when": [{"call": "yes", "not": true}]},
                {"name": "b", "wait": 9, "when": [{"call": "yes"}, {"chance": 0}]},
                {"name": "c", "wait": 9, "when": [{"noticed": ""}]},
                {"name": "d", "wait": 9, "when": [{"value": "a", "above": 0, "below": 1}, {"chance": 1}]}
            ]}),
            vec![(
                12,
                "first Running, .a Failed, .b Failed, .c Failed, .d Running",
            )],
        ),
        (
            json!({"first": [{"call": "odd"}, {"call": "breaks"}, wait("then", 9.0)]}),
            vec![(
                12,
                "first Running, .call odd Failed, .call breaks Failed, .then Running",
            )],
        ),
        (
            json!({"any": [wait("same", 9.0), wait("same", 9.0), wait("same", 9.0)]}),
            vec![
                (12, "any Running, .same Running"),
                (60, "any Running, .same Running"),
            ],
        ),
    ];
    let mut stage = Stage::new();
    for (tree, expected) in rows {
        stage.write(&json!({"values": {"a": 0.5, "b": 0, "c": 1}, "do": tree}));
        let who = stage.engine.spawn(json!({
            "Name": "one", "Behaviour": {"file": FILE}, "Script": {"file": "one.ts"},
        }));
        stage.engine.call(json!({"do": "pause"}));
        for (ticks, expected) in expected {
            stage.step(ticks);
            assert_eq!(stage.thinks(who), expected, "{tree}");
        }
        stage.engine.call(json!({"do": "stop"}));
        assert_eq!(stage.thinks(who), "", "stop takes it back");
        stage.engine.call(json!({"do": "despawn", "id": who}));
    }
}

#[test]
fn a_wrong_file_is_refused_with_the_place() {
    let mut stage = Stage::new();
    // The tree, and what the refusal has in it.
    let rows = [
        (json!({"first": [{"nap": 1}]}), "unknown field `nap`"),
        (
            json!({"all": [{"name": "both", "wait": 1, "call": "x"}]}),
            "says exactly one thing",
        ),
        (
            json!({"name": "guard", "first": [{"name": "odd"}]}),
            "one.behaviour.json:9",
        ),
        (json!({"best": [{"wait": 1}]}), "has a \"score\""),
        (json!({"wait": [3, 1]}), "the lesser number first"),
        (json!({"wait": "long"}), "seconds, or two numbers"),
        (json!({"go": "home", "speed": 2}), "speed is from 0 to 1"),
        (json!({"wait": 1, "speed": 1}), "go with \"go\""),
        (
            json!({"wait": 1, "when": [{"value": "anger", "above": 1}]}),
            "\"anger\"",
        ),
        (
            json!({"wait": 1, "when": [{}]}),
            "a condition says exactly one thing",
        ),
        (json!({"set": {"anger": 1}}), "\"anger\""),
        (
            json!({"go": {"wander": 5}, "score": [{"value": "a", "from": 1}]}),
            "from one number to another",
        ),
        (
            json!({"ask": "What?", "choose": [{"wait": 1}, {"wait": 2}]}),
            "each with another name",
        ),
        (
            json!({"choose": [{"wait": 1}, {"call": "x"}]}),
            "go with \"ask\"",
        ),
        (json!({"wait": 1, "sees": true}), "go with \"ask\""),
    ];
    for (tree, expected) in rows {
        stage.write(&json!({"values": {"a": 1}, "do": tree}));
        let spawn = json!({"do": "spawn", "components": {"Behaviour": {"file": FILE}}});
        let error = stage.engine.refused(spawn).to_string();
        assert!(error.contains(expected), "{tree}: {error}");
    }
    stage.write(&json!({"values": {"a": 1}, "do": {"wait": 1}}));
    for (behaviour, expected) in [
        (json!({"file": "guard.json"}), ".behaviour.json"),
        (
            json!({"file": "none.behaviour.json"}),
            "none.behaviour.json",
        ),
        (json!({"file": FILE, "values": {"b": 1}}), "\"b\""),
    ] {
        let spawn = json!({"do": "spawn", "components": {"Behaviour": behaviour}});
        let error = stage.engine.refused(spawn).to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn what_the_entity_lacks_is_listed() {
    let mut stage = Stage::new();
    let rows = [
        (json!({"ask": "Greet"}), json!({}), Some("has no Persona")),
        (json!({"go": "home"}), json!({}), Some("has no Navigator")),
        (json!({"go": "home"}), json!({"Navigator": {}}), None),
        (
            json!({"go": {"mark": "round"}}),
            json!({"Navigator": {}}),
            Some("\"round\""),
        ),
        (
            json!({"wait": 1, "when": [{"noticed": ""}]}),
            json!({}),
            Some("has no Senses"),
        ),
        (
            json!({"wait": 1, "when": [{"noticed": ""}]}),
            json!({"Senses": {}}),
            None,
        ),
        (json!({"call": "strike"}), json!({}), Some("Script")),
        (
            json!({"call": "fly"}),
            json!({"Script": {"file": "one.ts"}}),
            Some("fly"),
        ),
        (
            json!({"call": "strike"}),
            json!({"Script": {"file": "one.ts"}}),
            None,
        ),
    ];
    for (tree, others, expected) in rows {
        stage.write(&json!({"do": tree}));
        let mut components = json!({"Behaviour": {"file": FILE}});
        let all = components.as_object_mut().unwrap();
        all.extend(others.as_object().unwrap().clone());
        let id = stage.engine.spawn(components);
        let [listed] = &stage.listed()[..] else {
            panic!("one file");
        };
        assert_eq!((&*listed.file, &listed.entities[..]), (FILE, &[id][..]));
        let error = listed.error.as_ref().map(|error| error.text.clone());
        match expected {
            Some(expected) => assert!(
                error.as_ref().is_some_and(|error| error.contains(expected)),
                "{tree}: {error:?}"
            ),
            None => assert_eq!(error, None, "{tree}"),
        }
        stage.engine.call(json!({"do": "despawn", "id": id}));
    }
}

#[test]
fn a_change_of_the_file_shows_in_the_game_and_a_broken_one_does_not() {
    let mut stage = Stage::new();
    stage.write(&json!({"do": {"name": "old", "wait": 99}}));
    let who = stage.engine.spawn(json!({"Behaviour": {"file": FILE}}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(6);
    assert_eq!(stage.thinks(who), "old Running");
    stage.write(&json!({"do": {"name": "a new one", "wait": 99}}));
    stage.step(1);
    stage.step(6);
    assert_eq!(stage.thinks(who), "a new one Running");
    stage.write(&json!({"do": {"name": "a broken one", "wait": -99}}));
    stage.step(1);
    stage.step(6);
    assert_eq!(stage.thinks(who), "a new one Running");
    let error = stage.listed().remove(0).error.unwrap();
    assert_eq!(error.line, Some(3), "{error:?}");
}

/// A floor with a wall across, open at one end; a guard with a round of two marks before it, and somebody behind it.
fn yard(stage: &mut Stage) -> (Id, Id) {
    stage.write(&json!({"values": {"alarms": 0}, "do": {"first": [
        {"name": "chase", "when": [{"noticed": "player", "state": "Present"}], "all": [
            {"go": "noticed", "speed": 1, "near": 1.2},
            {"call": "strike", "with": 0.2}
        ]},
        {"name": "search", "when": [{"noticed": "player", "state": "Remembered"}], "all": [
            {"go": "noticed", "speed": 0.6},
            {"name": "look around", "wait": [1, 2]}
        ]},
        {"name": "patrol", "all": [{"go": {"mark": "round"}, "speed": 0.4}, {"wait": 0.5}]}
    ]}}));
    let slab = |size: [f32; 3], at: [f32; 3]| json!({"Solid": {"Of": {"Cuboid": {"size": size}}}, "RigidBody": "Static", "Transform": {"translation": at}});
    let engine = &mut stage.engine;
    engine.spawn(slab([24.0, 1.0, 24.0], [0.0, -0.5, 0.0]));
    engine.spawn(slab([18.0, 4.0, 0.5], [-3.0, 2.0, -4.0]));
    engine.spawn(json!({"Navmesh": {"size": [26, 12, 26]}}));
    let mark = |at: [f32; 3]| json!({"Transform": {"translation": at}});
    let marks = [[-5.0, 0.0, 2.0], [5.0, 0.0, 2.0]].map(|at| engine.spawn(mark(at)));
    let body = |at: [f32; 3]| json!({"Solid": {"Of": {"Capsule": {"radius": 0.3, "length": 1.2}}}, "Transform": {"translation": at}});
    let mut guard = body([-5.0, 0.9, 5.0]);
    guard.as_object_mut().unwrap().extend(
        json!({
            "Name": "guard",
            "Behaviour": {"file": FILE, "marks": {"round": marks}},
            "Script": {"file": "one.ts"},
            "Navigator": {},
            "Senses": {"cone": 360, "memory": 4},
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    let guard = engine.spawn(guard);
    let mut player = body([-5.0, 0.9, -8.0]);
    player["Presence"] = json!({"side": "player"});
    player["RigidBody"] = json!("Kinematic");
    (guard, engine.spawn(player))
}

#[test]
fn a_guard_leaves_its_round_for_whom_it_sees_and_goes_back() {
    let mut stage = Stage::new();
    let (guard, player) = yard(&mut stage);
    let listed = stage.listed().remove(0);
    assert_eq!(listed.error, None);
    let names = json!({"values": {"alarms": 0.0}, "marks": {"round": []}});
    assert_eq!(json!(listed.names), names);
    stage.engine.call(json!({"do": "pause"}));
    let at = |stage: &mut Stage, id: Id| {
        let at = stage.part(id, "Transform")["translation"].clone();
        [0, 2].map(|axis| at[axis].as_f64().unwrap())
    };
    // Steps until the thoughts have this in them.
    let until = |stage: &mut Stage, what: &str| {
        for _ in 0..200 {
            stage.step(6);
            if stage.thinks(guard).contains(what) {
                return;
            }
        }
        panic!("never {what}: {}", stage.thinks(guard));
    };
    let round = [[-5.0, 2.0], [5.0, 2.0], [-5.0, 2.0]];
    for mark in round {
        until(&mut stage, ".wait Running");
        let [x, z] = at(&mut stage, guard);
        assert!((x - mark[0]).hypot(z - mark[1]) < 0.6, "{x} {z}: {mark:?}");
        until(&mut stage, ".go to round Running");
    }
    stage.set(player, "Transform", "translation", json!([0.0, 0.9, 6.0]));
    until(&mut stage, "chase Running, ..go to whom it noticed Running");
    assert_eq!(stage.part(guard, "Thoughts")["noticed"], json!(player));
    until(&mut stage, "..call strike Running");
    assert_eq!(stage.part(guard, "Name"), "guard!");
    let [x, z] = at(&mut stage, guard);
    assert!(x.hypot(z - 6.0) < 1.8, "{x} {z}");
    // Behind the wall.
    stage.set(player, "Transform", "translation", json!([-8.0, 0.9, -8.0]));
    until(&mut stage, "search Running");
    until(&mut stage, "patrol Running");
    until(&mut stage, ".wait Running");
    stage.engine.call(json!({"do": "stop"}));
    assert_eq!(stage.part(guard, "Navigator")["goal"], "None");
}

#[test]
fn it_repeats_to_the_tick() {
    let mut ends = Vec::new();
    for _ in 0..2 {
        let mut stage = Stage::new();
        let (_, player) = yard(&mut stage);
        for steps in [&[400, 500][..], &[150, 1, 249, 500]] {
            stage.engine.call(json!({"do": "pause"}));
            let mut gone = 0;
            for ticks in steps {
                if gone == 400 {
                    stage.set(player, "Transform", "translation", json!([0.0, 0.9, 6.0]));
                }
                stage.step(*ticks);
                gone += ticks;
            }
            ends.push(stage.engine.scene());
            stage.engine.call(json!({"do": "stop"}));
        }
    }
    assert!(ends.windows(2).all(|two| two[0] == two[1]));
}

#[test]
fn the_marks_of_an_instance_are_its_own() {
    let mut stage = Stage::new();
    stage.write(&json!({"do": {"go": {"mark": "post"}}}));
    let path = stage.dir.path().join("guard.bsn");
    let mark = stage.engine.spawn(json!({}));
    let who = stage
        .engine
        .spawn(json!({"Behaviour": {"file": FILE, "marks": {"post": [mark]}}, "Navigator": {}}));
    stage.engine.call(json!({"do": "save", "path": path}));
    stage.engine.call(json!({"do": "new_scene"}));
    let instance = stage.engine.spawn(json!({"Instance": "guard.bsn"}));
    let inside = stage.part(inner_id(instance, who), "Behaviour");
    assert_eq!(inside["marks"], json!({"post": [inner_id(instance, mark)]}));
}
