//! Characters that find their way: around what is in the way and around each other, over links, after one that moves; what
//! they tell; and the same to the tick in every run.

mod common;
#[path = "common/ear.rs"]
mod ear;

use common::Engine;
use ear::Ear;
use locus_protocol::Id;
use serde_json::{Value, json};

static SIGNALS: [&str; 4] = ["arrived", "lost", "blocked", "knocked"];
/// Of the capsule below, from its middle to its feet.
const FEET: f32 = 0.9;

struct Stage {
    engine: Engine,
    ear: Ear,
    /// The floor behind the gap.
    beyond: Id,
}

fn slab(size: [f32; 3], at: [f32; 3]) -> Value {
    json!({"Solid": {"Of": {"Cuboid": {"size": size}}}, "RigidBody": "Static", "Transform": {"translation": at}})
}

impl Stage {
    /// Two floors of 20 by 9 metres at height 0, with a gap of 2 m between them, and a navmesh.
    fn new() -> Self {
        let mut engine = Engine::new();
        let ear = Ear::new(&mut engine, &SIGNALS);
        engine.spawn(slab([20.0, 1.0, 9.0], [0.0, -0.5, 5.5]));
        let beyond = engine.spawn(slab([20.0, 1.0, 9.0], [0.0, -0.5, -5.5]));
        engine.spawn(json!({"Navmesh": {"size": [24, 12, 24]}}));
        Self {
            engine,
            ear,
            beyond,
        }
    }

    fn walker(&mut self, at: [f32; 3], goal: Value) -> Id {
        let walker = self.walks(at, goal);
        self.engine.spawn(walker)
    }

    fn walks(&self, at: [f32; 3], goal: Value) -> Value {
        let connections = self.ear.connections();
        json!({
            "Navigator": {"goal": goal},
            "Solid": {"Of": {"Capsule": {"radius": 0.3, "length": 1.2}}},
            "Transform": {"translation": [at[0], at[1] + FEET, at[2]]},
            "Connections": connections,
        })
    }

    /// Something that tells the ear what it emits.
    fn link(&mut self, link: Value, at: [f32; 3]) -> Id {
        let connections = self.ear.connections();
        self.engine.spawn(
            json!({"NavLink": link, "Transform": {"translation": at}, "Connections": connections}),
        )
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn set(&mut self, id: Id, component: &str, path: &str, value: Value) {
        self.engine.call(
            json!({"do": "set", "id": id, "component": component, "path": path, "value": value}),
        );
    }

    fn feet(&mut self, id: Id) -> [f32; 3] {
        let at = &self.engine.get(id).components["Transform"]["translation"];
        let [x, y, z] = [0, 1, 2].map(|axis| at[axis].as_f64().unwrap() as f32);
        [x, y - FEET, z]
    }

    fn state(&mut self, id: Id) -> String {
        self.engine.get(id).components["Route"]["state"]
            .as_str()
            .unwrap()
            .into()
    }

    fn heard(&mut self) -> String {
        self.ear.heard(&mut self.engine)
    }

    /// Steps until it is in a state; so many ticks are enough for all here.
    fn until(&mut self, id: Id, state: &str) {
        for _ in 0..90 {
            self.step(10);
            if self.state(id) == state {
                return;
            }
        }
        let route = self.engine.get(id).components["Route"].clone();
        panic!("not {state} at {:?}: {route}", self.feet(id));
    }
}

fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn it_walks_around_what_is_in_the_way() {
    let mut stage = Stage::new();
    stage.engine.spawn(slab([14.0, 3.0, 1.0], [-3.0, 1.5, 5.5]));
    let goal = [-6.0, 0.0, 8.0];
    let who = stage.walker([-6.0, 0.0, 3.0], json!({"Place": goal}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(60);
    let route = stage.engine.get(who).components["Route"].clone();
    assert_eq!(route["state"], "Walking");
    // To the end of the wall at 4 and back is 20 m, of which it has gone less than 5.
    let metres = route["metres"].as_f64().unwrap();
    assert!((15.0..22.0).contains(&metres), "{route}");
    stage.until(who, "Arrived");
    let at = stage.feet(who);
    assert!(far(at, goal) < 0.35, "{at:?}");
    assert_eq!(stage.heard(), format!("arrived:{}", who.0));

    // Without a goal its Steer is anybody's.
    stage.set(who, "Navigator", "goal", json!("None"));
    stage.step(2);
    assert_eq!(stage.state(who), "Idle");
    stage.set(who, "Steer", "go", json!([1, 0]));
    stage.step(60);
    assert!(stage.feet(who)[0] > at[0] + 2.0);
}

#[test]
fn it_goes_round_one_that_stands_or_waits_for_it() {
    // Where the other stands, half the width of a corridor around the way or 0 for open ground, and whether one gets by.
    let rows = [
        ([0.0, 3.0], 0.0, true),
        ([0.0, 3.5], 0.0, true),
        ([0.0, 3.0], 1.2, true),
        ([0.0, 3.3], 0.9, true),
        // Beside the goal, which leaves room.
        ([6.0, 3.7], 0.0, true),
        ([0.0, 3.0], 0.9, false),
        ([0.0, 3.0], 0.75, false),
        // On the goal.
        ([6.0, 3.0], 0.0, false),
    ];
    for ([x, z], half, passes) in rows {
        let what = format!("{x} {z} {half}");
        let mut stage = Stage::new();
        if half > 0.0 {
            for side in [-1.0, 1.0] {
                let wall = [0.0, 1.5, 3.0 + side * (half + 0.2)];
                stage.engine.spawn(slab([10.0, 3.0, 0.4], wall));
            }
        }
        let other = stage.engine.spawn(json!({
            "Character": {},
            "Solid": {"Of": {"Capsule": {"radius": 0.3, "length": 1.2}}},
            "Transform": {"translation": [x, FEET, z]},
        }));
        let who = stage.walker([-6.0, 0.0, 3.0], json!({"Place": [6.0, 0.0, 3.0]}));
        stage.engine.call(json!({"do": "pause"}));
        stage.step(10);
        let mut last = stage.feet(who);
        // Ten ticks at a time, so long as it walks on at no less than 2 metres a second.
        for _ in 0..30 {
            stage.step(10);
            let now = stage.feet(who);
            if far(now, last) < 2.0 / 6.0 {
                break;
            }
            last = now;
        }
        stage.step(120);
        let route = stage.engine.get(who).components["Route"].clone();
        let heard = stage.heard();
        if passes {
            assert_eq!(route["state"], "Arrived", "{what}: {:?}", stage.feet(who));
            assert!(!heard.contains("blocked"), "{what}: {heard}");
            continue;
        }
        assert_eq!(route["blocked"], json!(other.0), "{what}: {route}");
        assert_eq!(heard.matches("blocked").count(), 1, "{what}: {heard}");
        let stands = stage.feet(who);
        stage.step(30);
        assert_eq!(stage.feet(who), stands, "{what}");
        stage.set(other, "Transform", "translation.z", json!(8));
        stage.set(other, "Transform", "translation.x", json!(-9));
        stage.until(who, "Arrived");
    }
}

#[test]
fn it_goes_as_near_as_it_gets() {
    let mut stage = Stage::new();
    // On the other side of the gap.
    let who = stage.walker([0.0, 0.0, 6.0], json!({"Place": [0, 0, -5]}));
    stage.engine.call(json!({"do": "pause"}));
    stage.until(who, "Lost");
    let z = stage.feet(who)[2];
    assert!((1.0..2.0).contains(&z), "{z}");
    assert_eq!(stage.heard(), format!("lost:{}", who.0));
    // A bridge is ground as any other.
    stage.engine.spawn(slab([3.0, 1.0, 3.0], [0.0, -0.5, 0.0]));
    stage.until(who, "Arrived");
}

#[test]
fn it_follows_one_that_moves() {
    let mut stage = Stage::new();
    let first = stage.walker([8.0, 0.0, 6.0], json!({"Place": [-8, 0, 6]}));
    let second = stage.walker([8.0, 0.0, 9.0], json!({"Entity": first}));
    stage.engine.call(json!({"do": "pause"}));
    stage.until(first, "Arrived");
    stage.until(second, "Arrived");
    let between = far(stage.feet(first), stage.feet(second));
    assert!((0.59..1.0).contains(&between), "{between}");
    stage.set(first, "Navigator", "goal", json!({"Place": [8, 0, 3]}));
    stage.until(first, "Arrived");
    stage.until(second, "Arrived");
    let between = far(stage.feet(first), stage.feet(second));
    assert!((0.59..1.0).contains(&between), "{between}");
}

#[test]
fn it_crosses_links_by_their_kind() {
    // Where it begins, where to, and the link.
    let rows = [
        ("Jump", 0.0, [0.0, 0.0, 1.2], [0.0, 0.0, -2.4]),
        ("Jump", 1.0, [0.0, 0.0, 1.2], [0.0, 1.0, -2.4]),
        ("Walk", -3.0, [0.0, 0.0, 1.2], [0.0, -3.0, -3.0]),
    ];
    for (by, height, from, to) in rows {
        let mut stage = Stage::new();
        // The far floor above or below.
        let beyond = stage.beyond;
        stage.set(
            beyond,
            "Transform",
            "translation",
            json!([0, height - 0.5, -5.5]),
        );
        stage.link(json!({"to": to, "by": by, "both_ways": false}), from);
        let who = stage.walker([0.0, 0.0, 6.0], json!({"Place": [3, height, -6]}));
        stage.engine.call(json!({"do": "pause"}));
        stage.until(who, "Arrived");
        let at = stage.feet(who);
        assert!((at[1] - height).abs() < 0.1, "{by} to {height}: {at:?}");
        assert_eq!(
            stage.heard(),
            format!("arrived:{}", who.0),
            "{by} to {height}"
        );
        // The way back is none.
        stage.set(who, "Navigator", "goal", json!({"Place": [0, 0, 6]}));
        stage.until(who, "Lost");
    }
}

#[test]
fn many_cross_one_link_one_after_the_other() {
    // From one end or from both, and the ticks for all twelve, with the way to the link and from it.
    for (by, both, ticks) in [
        ("Jump", false, 660),
        ("Jump", true, 900),
        ("Walk", true, 900),
    ] {
        let mut stage = Stage::new();
        if by == "Walk" {
            // A plank that is no ground for the navmesh.
            let mut plank = slab([1.2, 1.0, 2.0], [0.0, -0.5, 0.0]);
            plank["RigidBody"] = json!("Kinematic");
            stage.engine.spawn(plank);
        }
        stage.link(json!({"to": [0, 0, -2.8], "by": by}), [0.0, 0.0, 1.4]);
        let all: Vec<(Id, [f32; 3])> = (0..12)
            .map(|at| {
                let side = if both && at % 2 == 1 { -1.0 } else { 1.0 };
                let place = |side: f32| {
                    [
                        (at / 2) as f32 * 1.5 - 4.0,
                        0.0,
                        side * (4.0 + (at % 2) as f32),
                    ]
                };
                let goal = place(-side);
                (stage.walker(place(side), json!({"Place": goal})), goal)
            })
            .collect();
        stage.engine.call(json!({"do": "pause"}));
        stage.step(ticks);
        let left: Vec<_> = (all.iter())
            .map(|(id, _)| (stage.feet(*id), stage.state(*id)))
            .filter(|(_, state)| state != "Arrived")
            .collect();
        assert!(left.is_empty(), "{by}, from both ends: {both}: {left:?}");
        assert!(!stage.heard().contains("blocked"));
    }
}

#[test]
fn it_waits_at_a_door() {
    let mut stage = Stage::new();
    let mut door = slab([1.6, 2.2, 0.4], [0.0, 1.1, 5.0]);
    door["RigidBody"] = json!("Kinematic");
    let link = stage.link(json!({"to": [0, 0, -2], "by": "Door"}), [0.0, 0.0, 6.0]);
    // A wall with a hole.
    for x in [-5.4, 5.4] {
        stage.engine.spawn(slab([9.2, 3.0, 0.4], [x, 1.5, 5.0]));
    }
    // It keeps the navmesh out of the doorway.
    let sill = json!({"NavArea": {"size": [2, 2, 1], "closed": true}, "Transform": {"translation": [0, 0, 5]}});
    stage.engine.spawn(sill);
    let door = stage.engine.spawn(door);
    let who = stage.walker([3.0, 0.0, 8.0], json!({"Place": [3, 0, 2]}));
    stage.engine.call(json!({"do": "pause"}));
    stage.until(who, "AtDoor");
    stage.step(120);
    assert_eq!(stage.state(who), "AtDoor");
    assert_eq!(
        stage.engine.get(who).components["Route"]["link"],
        json!(link)
    );
    assert_eq!(stage.heard(), format!("knocked:{}", who.0));
    stage.set(door, "Transform", "translation", json!([0, 4, 5]));
    stage.until(who, "Arrived");
    // A locked one leaves no way.
    stage.set(link, "NavLink", "open", json!(false));
    stage.set(who, "Navigator", "goal", json!({"Place": [3, 0, 8]}));
    stage.until(who, "Lost");
}

/// Two rows of walkers who want to where the others are.
fn crowd(stage: &mut Stage) -> Vec<Id> {
    let place = |at: usize, side: f32| [at as f32 - 4.5, 0.0, 5.5 + side * 3.5];
    let mut all = Vec::new();
    for at in 0..10 {
        for side in [-1.0, 1.0] {
            let goal = place(at, -side);
            all.push(stage.walker(place(at, side), json!({"Place": goal})));
        }
    }
    all
}

#[test]
fn a_crowd_goes_around_each_other() {
    let mut stage = Stage::new();
    let all = crowd(&mut stage);
    stage.engine.call(json!({"do": "pause"}));
    for _ in 0..60 {
        stage.step(10);
        let places: Vec<[f32; 3]> = all.iter().map(|id| stage.feet(*id)).collect();
        for (at, one) in places.iter().enumerate() {
            for other in &places[at + 1..] {
                assert!(far(*one, *other) > 0.55, "{one:?} in {other:?}");
            }
        }
        if all.iter().all(|id| stage.state(*id) == "Arrived") {
            return;
        }
    }
    let states: Vec<String> = all.iter().map(|id| stage.state(*id)).collect();
    panic!("{states:?}");
}

#[test]
fn many_find_room_around_one_goal() {
    let mut stage = Stage::new();
    let goal = json!({"Place": [0, 0, 5]});
    let place = |at: usize| {
        [
            (at % 6) as f32 * 2.0 - 5.0,
            0.0,
            2.0 + (at / 6) as f32 * 2.0,
        ]
    };
    let all: Vec<Id> = (0..18)
        .map(|at| stage.walker(place(at), goal.clone()))
        .collect();
    stage.engine.call(json!({"do": "pause"}));
    for id in &all {
        stage.until(*id, "Arrived");
    }
    // And then there is quiet.
    stage.step(60);
    let before: Vec<[f32; 3]> = all.iter().map(|id| stage.feet(*id)).collect();
    stage.step(120);
    for (id, before) in all.iter().zip(before) {
        assert!(far(stage.feet(*id), before) < 0.05, "{id:?} walks on");
    }
}

#[test]
fn a_crowd_repeats_to_the_tick() {
    let mut stage = Stage::new();
    let all = crowd(&mut stage);
    let mut run = |ticks: [u32; 2]| {
        stage.engine.call(json!({"do": "pause"}));
        for ticks in ticks {
            stage.step(ticks);
        }
        let state: Vec<Value> = (all.iter())
            .map(|id| json!(stage.engine.get(*id).components))
            .collect();
        stage.engine.call(json!({"do": "stop"}));
        // An edit that is taken back leaves nothing behind.
        stage.engine.spawn(slab([1.0, 1.0, 1.0], [0.0, 0.5, 5.0]));
        stage.engine.call(json!({"do": "navmeshes"}));
        stage.engine.call(json!({"do": "undo"}));
        state
    };
    let first = run([100, 1]);
    for ticks in [[100, 1], [1, 100], [37, 64]] {
        assert!(first == run(ticks), "{ticks:?}");
    }
}

#[test]
fn what_no_navigator_can_be_is_refused() {
    let mut engine = Engine::new();
    for wrong in [
        json!({"speed": 2}),
        json!({"speed": -1}),
        json!({"distance": -1}),
    ] {
        engine.refused(json!({"do": "spawn", "components": {"Navigator": wrong}}));
    }
}

#[test]
fn it_goes_on_when_the_zero_moves() {
    let run = || {
        let mut stage = Stage::new();
        stage
            .engine
            .spawn(slab([80.0, 1.0, 9.0], [2060.0, -0.5, 5.5]));
        stage
            .engine
            .spawn(slab([1.0, 3.0, 6.0], [2070.0, 1.5, 4.0]));
        stage.engine.spawn(
            json!({"Navmesh": {"size": [84, 12, 24]}, "Transform": {"translation": [2060, 0, 0]}}),
        );
        let who = stage.walker([2035.0, 0.0, 2.0], json!({"Place": [2080.0, 0, 2]}));
        stage
            .engine
            .spawn(json!({"Camera3d": {}, "Follow": {"target": who}}));
        stage.engine.call(json!({"do": "pause"}));
        stage.step(10);
        let mut all = Vec::new();
        let mut next: Vec<Value> = Vec::new();
        while stage.state(who) == "Walking" {
            let components = stage.engine.get(who).components;
            let place = components["Route"]["next"].clone();
            if !next.contains(&place) {
                next.push(place);
            }
            all.push(components);
            stage.step(1);
        }
        assert_eq!(stage.state(who), "Arrived");
        assert_eq!(stage.heard(), format!("arrived:{}", who.0));
        let origin = stage
            .engine
            .0
            .world()
            .resource::<locus_engine::origin::Origin>()
            .0;
        assert!(origin.x > 0.0, "it did move");
        // Four on the way around the wall, and the goal, each the same to the last digit from both zeros.
        assert_eq!(next.len(), 5, "{next:?}");
        all
    };
    assert!(run() == run(), "it repeats");
}

#[test]
fn the_line_at_a_link_stays_when_the_zero_moves() {
    let run = |moves: bool| {
        let mut stage = Stage::new();
        for z in [5.5, -5.5] {
            stage
                .engine
                .spawn(slab([20.0, 1.0, 9.0], [2040.0, -0.5, z]));
        }
        // Two navmeshes that count from different middles, for walkers of two sizes.
        for (radius, z) in [(0.3, 0.0), (0.5, 4.0)] {
            stage.engine.spawn(json!({"Navmesh": {"size": [24, 12, 32], "radius": radius}, "Transform": {"translation": [2040, 0, z]}}));
        }
        stage.link(
            json!({"to": [0, 0, -3.2], "by": "Jump"}),
            [2040.0, 0.0, 1.6],
        );
        let camera = stage
            .engine
            .spawn(json!({"Camera3d": {}, "Transform": {"translation": [2040, 5, 0]}}));
        let all: Vec<Id> = (0..8)
            .map(|at| {
                let place = |side: f32| {
                    [
                        2037.0 + (at / 2) as f32 * 2.0,
                        0.0,
                        side * (4.5 + (at % 2) as f32 * 2.0),
                    ]
                };
                let mut walker = stage.walks(place(1.0), json!({"Place": place(-1.0)}));
                if at % 2 == 1 {
                    walker["Solid"] = json!({"Of": {"Capsule": {"radius": 0.5, "length": 0.8}}});
                }
                stage.engine.spawn(walker)
            })
            .collect();
        stage.engine.call(json!({"do": "pause"}));
        for part in 0..12 {
            stage.step(75);
            if moves {
                let x = if part % 2 == 0 { 2060 } else { -100 };
                stage.set(camera, "Transform", "translation.x", json!(x));
                stage.step(1);
                let world = stage.engine.0.world();
                let zero = world.resource::<locus_engine::origin::Origin>().0;
                assert_eq!(zero.x > 0.0, x > 0, "it did move");
            }
        }
        for id in &all {
            assert_eq!(stage.state(*id), "Arrived", "{:?}", stage.feet(*id));
        }
        assert!(!stage.heard().contains("blocked"));
    };
    run(false);
    run(true);
}

#[test]
fn it_goes_on_when_its_cell_comes_back() {
    let mut stage = Stage::new();
    let camera = stage
        .engine
        .spawn(json!({"Camera3d": {}, "Transform": {"translation": [500, 5, 0]}}));
    let cells = stage
        .engine
        .spawn(json!({"Cells": {"size": 64, "reach": 100}}));
    stage.engine.spawn(
        json!({"Navmesh": {"size": [30, 12, 24]}, "Transform": {"translation": [500, 0, 0]}}),
    );
    let walks = stage.walks([490.0, 0.0, 0.0], json!({"Place": [509.0, 0, 0]}));
    let mut put = |components: Value| {
        let spawn = json!({"do": "spawn", "parent": cells, "components": components});
        match stage.engine.call(spawn) {
            locus_protocol::Reply::Spawned(id) => id,
            other => panic!("{other:?}"),
        }
    };
    put(slab([24.0, 1.0, 9.0], [500.0, -0.5, 0.0]));
    let who = put(walks);
    let heard = format!("arrived:{}", who.0);
    let run = |stage: &mut Stage| {
        let leave = |stage: &mut Stage| {
            for x in [0, 500] {
                stage.set(camera, "Transform", "translation.x", json!(x));
                stage.step(30);
            }
        };
        stage.engine.call(json!({"do": "pause"}));
        stage.step(60);
        assert_eq!(stage.state(who), "Walking");
        leave(stage);
        assert_eq!(stage.state(who), "Walking");
        assert_eq!(stage.heard(), "");
        stage.until(who, "Arrived");
        assert_eq!(stage.heard(), heard);
        leave(stage);
        assert_eq!(
            (stage.state(who), stage.heard()),
            ("Arrived".into(), heard.clone())
        );
        let end = stage.feet(who);
        stage.engine.call(json!({"do": "stop"}));
        end
    };
    assert_eq!(run(&mut stage), run(&mut stage), "it repeats");
}
