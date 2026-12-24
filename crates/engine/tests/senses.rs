//! What one notices: in its cone and not behind something solid, sooner when near and in full view, by touch from behind, by
//! the sounds that others make; how it remembers and forgets, and what it tells.

mod common;
#[path = "common/ear.rs"]
mod ear;
#[path = "common/tone.rs"]
mod tone;

use common::Engine;
use ear::Ear;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id};
use serde_json::{Value, json};
use tone::{TONE, put};

static SIGNALS: [&str; 4] = ["noticed", "unseen", "forgotten", "heard"];

fn body(components: Value, at: [f32; 3]) -> Value {
    let mut body = json!({
        "Solid": {"Of": {"Capsule": {"radius": 0.3, "length": 1.2}}},
        "RigidBody": "Kinematic",
        "Transform": {"translation": at},
    });
    let all = body.as_object_mut().unwrap();
    all.extend(components.as_object().unwrap().clone());
    body
}

struct Stage {
    engine: Engine,
    ear: Ear,
    watcher: Id,
}

impl Stage {
    /// A watcher at the zero that looks along -Z, its eyes 0.7 up. The game is held.
    fn new(senses: Value, others: &[Value]) -> (Self, Vec<Id>) {
        let mut engine = Engine::new();
        let ear = Ear::new(&mut engine, &SIGNALS);
        // Shorter than the time between two looks.
        put(&engine.0.world().resource::<Project>().0, TONE, 0.02);
        let watcher = body(
            json!({"Senses": senses, "Connections": ear.connections()}),
            [0.0; 3],
        );
        let watcher = engine.spawn(watcher);
        let others = others
            .iter()
            .map(|other| engine.spawn(other.clone()))
            .collect();
        engine.call(json!({"do": "pause"}));
        let stage = Self {
            engine,
            ear,
            watcher,
        };
        (stage, others)
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn put(&mut self, id: Id, at: [f32; 3]) {
        self.engine.call(json!({"do": "set", "id": id, "component": "Transform", "path": "translation", "value": at}));
    }

    fn noticed(&mut self) -> Vec<Value> {
        let noticed = self.engine.get(self.watcher).components["Noticed"].clone();
        noticed.as_array().unwrap().clone()
    }
}

#[test]
fn it_sees_what_is_in_its_cone_and_not_hidden() {
    let someone = |at: [f32; 3]| body(json!({"Presence": {}}), at);
    let wall = |size: [f32; 3], at: [f32; 3]| json!({"Solid": {"Of": {"Cuboid": {"size": size}}}, "RigidBody": "Static", "Transform": {"translation": at}});
    let ahead = [0.0, 0.0, -8.0];
    // The scene, the senses, and whether it notices the first entity within a second.
    let rows = [
        ("ahead", vec![someone(ahead)], json!({}), true),
        ("behind", vec![someone([0.0, 0.0, 8.0])], json!({}), false),
        (
            "behind, seen all around",
            vec![someone([0.0, 0.0, 8.0])],
            json!({"cone": 360}),
            true,
        ),
        // 50 and 60 degrees to the side, of 55.
        (
            "on the edge",
            vec![someone([6.1, 0.0, -5.1])],
            json!({}),
            true,
        ),
        (
            "beside the cone",
            vec![someone([6.9, 0.0, -4.0])],
            json!({}),
            false,
        ),
        (
            "too far",
            vec![someone([0.0, 0.0, -21.0])],
            json!({}),
            false,
        ),
        (
            "in a bush",
            vec![body(json!({"Presence": {"visible": 0}}), ahead)],
            json!({}),
            false,
        ),
        (
            "with nothing to see",
            vec![body(json!({}), ahead)],
            json!({}),
            false,
        ),
        (
            "behind a wall",
            vec![someone(ahead), wall([4.0, 4.0, 0.5], [0.0, 0.0, -4.0])],
            json!({}),
            false,
        ),
        (
            "its head over a wall",
            vec![someone(ahead), wall([4.0, 2.0, 0.5], [0.0, -0.5, -7.0])],
            json!({}),
            true,
        ),
        (
            "of another side",
            vec![body(json!({"Presence": {"side": "guards"}}), ahead)],
            json!({"sides": ["player"]}),
            false,
        ),
        (
            "of that side",
            vec![body(json!({"Presence": {"side": "player"}}), ahead)],
            json!({"sides": ["player"]}),
            true,
        ),
    ];
    for (what, others, senses, expected) in rows {
        let (mut stage, others) = Stage::new(senses, &others);
        stage.step(90);
        let heard = stage.ear.heard(&mut stage.engine);
        let text = format!("noticed:{}", others[0].0);
        assert_eq!(heard, if expected { text.as_str() } else { "" }, "{what}");
        assert_eq!(!stage.noticed().is_empty(), expected, "{what}");
    }
}

#[test]
fn it_takes_longer_far_away_and_half_hidden() {
    let ticks = |visible: f32, z: f32| {
        let other = body(json!({"Presence": {"visible": visible}}), [0.0, 0.0, z]);
        let (mut stage, _) = Stage::new(json!({}), &[other]);
        let mut ticks = 0;
        while stage
            .noticed()
            .first()
            .is_none_or(|notice| notice["state"] != "Present")
        {
            stage.step(4);
            ticks += 4;
            assert!(ticks < 600, "{visible} at {z}");
        }
        ticks
    };
    let near = ticks(1.0, -2.0);
    // 0.3 seconds are 18 ticks.
    assert!((16..=28).contains(&near), "{near}");
    assert!(ticks(1.0, -18.0) > 2 * near);
    assert!(ticks(0.3, -2.0) > 2 * near);
}

#[test]
fn it_remembers_and_forgets() {
    let other = body(json!({"Presence": {}}), [0.0, 0.0, -5.0]);
    let (mut stage, others) = Stage::new(json!({"memory": 2}), &[other]);
    let other = others[0];
    stage.step(60);
    stage.put(other, [0.0, 0.0, 9.0]);
    stage.step(60);
    let noticed = stage.noticed();
    assert_eq!(noticed.len(), 1);
    assert_eq!(noticed[0]["state"], "Remembered");
    assert_eq!(noticed[0]["place"], json!([0.0, 0.0, -5.0]));
    let certainty = noticed[0]["certainty"].as_f64().unwrap();
    assert!((0.4..0.6).contains(&certainty), "{certainty}");
    // Seen again, it is known at once.
    stage.put(other, [0.0, 0.0, -9.0]);
    stage.step(5);
    assert_eq!(stage.noticed()[0]["state"], "Present");
    stage.put(other, [0.0, 0.0, 9.0]);
    stage.step(130);
    assert_eq!(stage.noticed(), Vec::<Value>::new());
    let id = other.0;
    assert_eq!(
        stage.ear.heard(&mut stage.engine),
        format!("noticed:{id} unseen:{id} noticed:{id} unseen:{id} forgotten:{id}")
    );
}

#[test]
fn it_feels_who_touches_it() {
    let behind = [0.0, 0.0, 2.0];
    let mut other = body(json!({"Presence": {}}), behind);
    other["RigidBody"] = json!("Dynamic");
    let (mut stage, others) = Stage::new(json!({}), &[other]);
    stage.step(10);
    assert_eq!(stage.noticed(), Vec::<Value>::new());
    stage.put(others[0], [0.0, 0.0, 0.59]);
    stage.step(5);
    let noticed = stage.noticed();
    assert_eq!(
        (&noticed[0]["by"], &noticed[0]["entity"]),
        (&json!("Touch"), &json!(others[0]))
    );
}

#[test]
fn it_hears_the_sounds_of_others() {
    let behind = [0.0, 0.0, 8.0];
    let loud = |sound: Value| {
        let mut all = json!({"file": TONE, "looped": true, "reach": 20});
        let fields = all.as_object_mut().unwrap();
        fields.extend(sound.as_object().unwrap().clone());
        body(
            json!({"Presence": {"side": "player"}, "Sound": all}),
            behind,
        )
    };
    let wall = json!({"Solid": {"Of": {"Cuboid": {"size": [9, 9, 0.5]}}}, "RigidBody": "Static", "Transform": {"translation": [0, 0, 4]}});
    let mut fire = loud(json!({}));
    fire.as_object_mut().unwrap().remove("Presence");
    // Who sounds, with what else is there, the senses, and how certain it is of it then, in hundredths.
    let rows = [
        ("near", vec![loud(json!({}))], json!({}), Some(65..67)),
        (
            "far",
            vec![loud(json!({"reach": 8.2}))],
            json!({}),
            Some(30..32),
        ),
        ("too far", vec![loud(json!({"reach": 7}))], json!({}), None),
        (
            "too quiet",
            vec![loud(json!({"volume": 0.3}))],
            json!({}),
            None,
        ),
        ("music", vec![loud(json!({"reach": 0}))], json!({}), None),
        ("off", vec![loud(json!({"on": false}))], json!({}), None),
        (
            "sharp ears",
            vec![loud(json!({"reach": 7}))],
            json!({"hearing": 2}),
            Some(55..57),
        ),
        ("deaf", vec![loud(json!({}))], json!({"hearing": 0}), None),
        (
            "of another side",
            vec![loud(json!({}))],
            json!({"sides": ["guards"]}),
            None,
        ),
        ("a fire", vec![fire], json!({}), None),
        (
            "behind a wall",
            vec![loud(json!({"reach": 16})), wall.clone()],
            json!({}),
            None,
        ),
        (
            "loud behind it",
            vec![loud(json!({"reach": 60})), wall.clone()],
            json!({}),
            Some(70..73),
        ),
        (
            "through it",
            vec![loud(json!({"reach": 16, "muffles": false})), wall],
            json!({}),
            Some(59..61),
        ),
    ];
    for (what, others, senses, expected) in rows {
        let (mut stage, others) = Stage::new(senses, &others);
        stage.step(90);
        let heard = stage.ear.heard(&mut stage.engine);
        let noticed = stage.noticed();
        let Some(expected) = expected else {
            assert_eq!((heard.as_str(), noticed.len()), ("", 0), "{what}");
            continue;
        };
        assert_eq!(heard, format!("heard:{}", others[0].0), "{what}");
        let certainty = noticed[0]["certainty"].as_f64().unwrap() * 100.0;
        assert!(
            expected.contains(&(certainty as i32)),
            "{what}: {certainty}"
        );
        assert_eq!(
            [
                &noticed[0]["state"],
                &noticed[0]["by"],
                &noticed[0]["place"]
            ],
            [&json!("Suspected"), &json!("Hearing"), &json!(behind)],
            "{what}"
        );
    }
}

#[test]
fn it_hears_a_step_whenever_that_is_and_whose_it_is() {
    let other = body(json!({"Presence": {}}), [0.0, 0.0, 9.0]);
    let (mut stage, others) = Stage::new(json!({"memory": 60}), &[other]);
    let id = others[0].0;
    let play =
        |with: Value| json!({"do": "play_sound", "file": TONE, "at": [2, 0, 5], "with": with});
    stage.engine.call(play(json!({})));
    stage.step(8);
    assert_eq!(stage.noticed(), Vec::<Value>::new(), "nobody made it");
    for ticks in [61, 62, 63, 64] {
        stage.engine.call(play(json!({"by": id})));
        stage.step(ticks + 8);
    }
    let heard = vec![format!("heard:{id}"); 4].join(" ");
    assert_eq!(stage.ear.heard(&mut stage.engine), heard);
    assert_eq!(stage.noticed()[0]["place"], json!([2.0, 0.0, 5.0]));
    let nobody = stage.engine.refused(play(json!({"by": 999})));
    assert_eq!(nobody, CommandError::NoEntity(Id(999)));
}

#[test]
fn it_hears_after_a_load_what_was_made_heard_before_it() {
    let other = body(json!({"Presence": {}}), [0.0, 0.0, 9.0]);
    let (mut stage, others) = Stage::new(json!({"memory": 60}), &[other]);
    let id = others[0].0;
    // Saved when the sound is over, before and after it was listened for.
    for ticks in [61, 62, 63, 64] {
        stage
            .engine
            .call(json!({"do": "play_sound", "file": TONE, "at": [2, 0, 5], "with": {"by": id}}));
        stage.step(2);
        stage
            .engine
            .call(json!({"do": "save_game", "name": "step"}));
        stage
            .engine
            .call(json!({"do": "load_game", "name": "step"}));
        stage.step(ticks + 8);
    }
    let heard = vec![format!("heard:{id}"); 4].join(" ");
    assert_eq!(stage.ear.heard(&mut stage.engine), heard);
}

#[test]
fn it_goes_on_hearing_whom_it_no_longer_sees() {
    let sound = json!({"file": TONE, "looped": true});
    let other = body(json!({"Presence": {}}), [0.0, 0.0, -5.0]);
    let (mut stage, others) = Stage::new(json!({"memory": 1}), &[other]);
    // Hung below it, as steps are below a character.
    stage
        .engine
        .call(json!({"do": "spawn", "parent": others[0], "components": {"Sound": sound}}));
    stage.step(60);
    assert_eq!(stage.noticed()[0]["by"], "Sight");
    stage.put(others[0], [0.0, 0.0, 9.0]);
    stage.step(120);
    let noticed = stage.noticed();
    assert_eq!(
        [
            &noticed[0]["state"],
            &noticed[0]["by"],
            &noticed[0]["place"]
        ],
        [
            &json!("Remembered"),
            &json!("Hearing"),
            &json!([0.0, 0.0, 9.0])
        ]
    );
    let id = others[0].0;
    assert_eq!(
        stage.ear.heard(&mut stage.engine),
        format!("noticed:{id} unseen:{id}")
    );
}

#[test]
fn it_repeats_to_the_tick() {
    let others: Vec<Value> = (0..12)
        .map(|at| {
            let (x, z) = (at as f32 * 1.5 - 8.0, -4.0 - (at % 5) as f32 * 3.0);
            body(
                json!({"Presence": {}, "Senses": {"cone": 200}}),
                [x, 0.0, z],
            )
        })
        .collect();
    let run = |ticks: [u32; 3]| {
        let (mut stage, others) = Stage::new(json!({}), &others);
        for (ticks, other) in ticks.into_iter().zip(&others) {
            stage.step(ticks);
            stage.put(*other, [0.0, 0.0, -2.0]);
        }
        let all: Vec<Value> = (others.iter())
            .map(|id| stage.engine.get(*id).components["Noticed"].clone())
            .collect();
        (all, stage.noticed(), stage.ear.heard(&mut stage.engine))
    };
    assert_eq!(run([13, 30, 50]), run([13, 30, 50]));
}

#[test]
fn it_notices_the_same_far_away() {
    let run = |x: f32| {
        let mut engine = Engine::new();
        engine.call(json!({"do": "new_scene"}));
        // The engine's zero goes where the camera is.
        engine.spawn(json!({"Camera3d": {}, "Transform": {"translation": [x, 5, 9]}}));
        let watcher = engine.spawn(body(json!({"Senses": {}}), [x, 0.0, 0.0]));
        let ahead = engine.spawn(body(json!({"Presence": {}}), [x + 3.0, 0.0, -11.0]));
        engine.spawn(body(json!({"Presence": {}}), [x - 2.5, 0.0, -14.0]));
        engine.spawn(json!({"Solid": {"Of": {"Cuboid": {"size": [3, 1, 0.5]}}}, "RigidBody": "Static", "Transform": {"translation": [x - 2.0, -0.5, -9.0]}}));
        engine.call(json!({"do": "pause"}));
        let mut all = Vec::new();
        for at in 0..40 {
            if at == 25 {
                engine.call(json!({"do": "set", "id": ahead, "component": "Transform", "path": "translation.z", "value": 9}));
            }
            engine.call(json!({"do": "step", "ticks": 4}));
            let mut noticed = engine.get(watcher).components["Noticed"].clone();
            for notice in noticed.as_array_mut().unwrap() {
                let along = notice["place"][0].as_f64().unwrap() - f64::from(x);
                notice["place"][0] = json!(along);
            }
            all.push(noticed);
        }
        let last = all.last().unwrap().as_array().unwrap().len();
        assert_eq!(last, 2, "{all:?}");
        all
    };
    assert_eq!(run(0.0), run(102_400.0));
}

#[test]
fn it_keeps_what_it_knows_when_cells_go_and_come() {
    let mut engine = Engine::new();
    let ear = Ear::new(&mut engine, &SIGNALS);
    let camera = engine.spawn(json!({"Camera3d": {}, "Transform": {"translation": [0, 5, 0]}}));
    let cells = engine.spawn(json!({"Cells": {"size": 64, "reach": 100}}));
    let mut put = |components: Value| match engine
        .call(json!({"do": "spawn", "parent": cells, "components": components}))
    {
        locus_protocol::Reply::Spawned(id) => id,
        other => panic!("{other:?}"),
    };
    // They are 180 m apart, each in a cell of its own, and it can see so far.
    let watches = json!({"Senses": {"sight": 400, "cone": 360, "memory": 2}, "Connections": ear.connections()});
    let sleeper = put(body(watches, [200.0, 0.0, 0.0]));
    let seen = put(body(json!({"Presence": {}}), [20.0, 0.0, 0.0]));
    let go = |engine: &mut Engine, x: f32, ticks: u32| {
        engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": x}));
        engine.call(json!({"do": "step", "ticks": ticks}));
    };
    engine.call(json!({"do": "pause"}));
    // Between them both are there.
    go(&mut engine, 110.0, 90);
    let id = seen.0;
    assert_eq!(ear.heard(&mut engine), format!("noticed:{id}"));
    // The sleeper is away for longer than it remembers. For it no time goes by.
    go(&mut engine, 0.0, 300);
    assert_eq!(ear.heard(&mut engine), format!("noticed:{id}"));
    go(&mut engine, 110.0, 30);
    assert_eq!(ear.heard(&mut engine), format!("noticed:{id}"));
    // Now the other is away. It is remembered where it was, then forgotten, and noticed as the same one again.
    go(&mut engine, 260.0, 60);
    let noticed = engine.get(sleeper).components["Noticed"].clone();
    assert_eq!(
        (&noticed[0]["state"], &noticed[0]["place"]),
        (&json!("Remembered"), &json!([20.0, 0.0, 0.0]))
    );
    go(&mut engine, 260.0, 120);
    go(&mut engine, 110.0, 90);
    assert_eq!(
        ear.heard(&mut engine),
        format!("noticed:{id} unseen:{id} forgotten:{id} noticed:{id}")
    );
}

#[test]
fn what_no_senses_can_be_is_refused() {
    let mut engine = Engine::new();
    for wrong in [
        json!({"Senses": {"cone": 361}}),
        json!({"Senses": {"sight": -1}}),
        json!({"Senses": {"hearing": -1}}),
        json!({"Senses": {"memory": 0}}),
        json!({"Presence": {"visible": 1.5}}),
    ] {
        engine.refused(json!({"do": "spawn", "components": wrong}));
    }
}
