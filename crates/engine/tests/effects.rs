//! Effects: which files are taken, who plays which and for how long. Without a GPU, so nothing here sees a particle.

mod common;

use std::fs;
use std::path::Path;

use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Effects, Mode, Reply};
use serde_json::{Value, json};
use tempfile::TempDir;

const HIT: &str = "hit.effect.json";
const FIRE: &str = "fire.effect.json";

fn put(project: &Path, file: &str, content: &Value) {
    let file = project.join("assets").join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content.to_string()).unwrap();
}

fn engine() -> (Engine, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        HIT,
        &json!({"seconds": 0.0, "parts": [{"burst": 5, "life": [0.1, 0.5]}]}),
    );
    put(
        dir.path(),
        FIRE,
        &json!({"seconds": 0.25, "parts": [{"rate": 20}, {"look": "Trail", "life": [0.1, 0.2]}]}),
    );
    let path = dir.path().to_path_buf();
    let engine = Engine::with(move |app| {
        app.insert_resource(Project(path));
    });
    (engine, dir)
}

fn effects(engine: &mut Engine) -> Effects {
    match engine.call(json!({"do": "effects"})) {
        Reply::Effects(effects) => effects,
        other => panic!("{other:?}"),
    }
}

/// Of each that plays: whose, which, for how many ticks, and whether more is to come.
fn playing(engine: &mut Engine) -> Vec<(Option<u64>, String, u32, bool)> {
    let all = effects(engine).playing.into_iter();
    all.map(|one| {
        let ticks = (one.seconds * 60.0).round() as u32;
        (one.id.map(|id| id.0), one.file, ticks, one.flows)
    })
    .collect()
}

fn step(engine: &mut Engine, ticks: u32) {
    engine.call(json!({"do": "step", "ticks": ticks}));
}

#[test]
fn a_wrong_file_is_told_with_what_would_be_right() {
    let (mut engine, dir) = engine();
    let part = |part: Value| json!({"parts": [part]});
    let rows = [
        (json!({}), "it has no parts"),
        (
            json!({"seconds": -1.0, "parts": [{"burst": 1}]}),
            "seconds is not below 0",
        ),
        (part(json!({})), "part 0: nothing comes of it"),
        (
            part(json!({"rate": -1.0, "burst": 1})),
            "rate is not below 0",
        ),
        (part(json!({"rate": 1e6})), "no more than 100000"),
        (
            part(json!({"burst": 1, "life": [2, 1]})),
            "the least and the most seconds",
        ),
        (
            part(json!({"burst": 1, "life": [0, 0]})),
            "the least and the most seconds",
        ),
        (
            part(json!({"burst": 1, "from": {"Sphere": {"radius": -1}}})),
            "a radius or size",
        ),
        (
            part(json!({"burst": 1, "speed": [-1, 1]})),
            "turn the effect",
        ),
        (part(json!({"burst": 1, "spread": 200})), "from 0 to 180"),
        (part(json!({"burst": 1, "drag": -1})), "drag"),
        (part(json!({"burst": 1, "vary": 2})), "vary and lit"),
        (
            part(json!({"burst": 1, "color": [[2, 0, 0, 1]]})),
            "each four numbers",
        ),
        (part(json!({"burst": 1, "glow": -1})), "glow"),
        (
            part(json!({"burst": 1, "bounce": 2})),
            "bounce is from 0 to 1",
        ),
        (
            part(json!({"burst": 1, "look": {"Picture": {"file": "a.gif"}}})),
            "PNG or JPEG",
        ),
        (
            part(json!({"burst": 1, "look": {"Picture": {"file": "a.png"}}})),
            "there is no file",
        ),
        (part(json!({"burst": 1, "look": "Smok"})), "Smok"),
        (
            part(json!({"burst": 1, "from": {"Sphere": {}}})),
            ".parts[0].from leaves out something",
        ),
    ];
    for (content, right) in rows {
        put(dir.path(), "bad.effect.json", &content);
        let CommandError::BadValue(error) = engine
            .refused(json!({"do": "spawn", "components": {"Effect": {"file": "bad.effect.json"}}}))
        else {
            panic!("{content}");
        };
        assert!(error.contains(right), "{content}: {error}");
        let listed = effects(&mut engine).files.remove(0);
        assert_eq!(listed.file, "bad.effect.json");
        assert!(listed.error.unwrap().text.contains(right), "{content}");
    }
    for (file, right) in [("fires.effect.json", FIRE), ("fire.json", ".effect.json")] {
        let spawn = json!({"do": "spawn", "components": {"Effect": {"file": file}}});
        let error = format!("{:?}", engine.refused(spawn));
        assert!(error.contains(right), "{error}");
    }
    // Someone is about to choose one.
    engine.spawn(json!({"Effect": {}}));
    assert_eq!(playing(&mut engine), []);
}

#[test]
fn an_effect_plays_with_its_entity_and_begins_anew_when_turned_on() {
    let (mut engine, dir) = engine();
    let id =
        engine.spawn(json!({"Effect": {"file": FIRE}, "Transform": {"translation": [1, 2, 3]}}));
    let set = |engine: &mut Engine, path: &str, value: Value| {
        engine.call(
            json!({"do": "set", "id": id, "component": "Effect", "path": path, "value": value}),
        );
    };
    let fire = |ticks, flows| vec![(Some(id.0), FIRE.to_owned(), ticks, flows)];
    let listed = effects(&mut engine);
    assert_eq!(listed.playing[0].at, [1.0, 2.0, 3.0]);
    assert_eq!(listed.files[0].entities, [id]);
    assert_eq!(
        playing(&mut engine),
        fire(0, true),
        "a scene that is edited stands still"
    );
    engine.call(json!({"do": "pause"}));
    step(&mut engine, 40);
    assert_eq!(playing(&mut engine), fire(40, true));
    set(&mut engine, "on", json!(false));
    step(&mut engine, 5);
    assert_eq!(playing(&mut engine), fire(45, false));
    set(&mut engine, "on", json!(true));
    step(&mut engine, 5);
    assert_eq!(playing(&mut engine), fire(5, true));
    // A file that got worse does not stop it.
    put(dir.path(), FIRE, &json!({"parts": []}));
    step(&mut engine, 5);
    assert_eq!(playing(&mut engine), fire(10, true));
    engine.call(json!({"do": "despawn", "id": id}));
    assert_eq!(playing(&mut engine), []);
}

#[test]
fn a_burst_is_over_by_itself_or_with_the_game() {
    let (mut engine, dir) = engine();
    let burst = |file: &str| json!({"do": "burst", "file": file, "at": [0, 1, 0]});
    assert_eq!(
        engine.refused(burst(HIT)),
        CommandError::WrongMode(Mode::Edit)
    );
    fs::create_dir(dir.path().join("scripts")).unwrap();
    let source = format!(
        r#"import {{ burst }} from "locus"; let ticks = 0;
        export function tick() {{ if (++ticks === 2) burst("{HIT}", [0, 1, 0]); }}"#
    );
    fs::write(dir.path().join("scripts/hit.ts"), source).unwrap();
    engine.spawn(json!({"Script": {"file": "scripts/hit.ts"}}));
    engine.call(json!({"do": "pause"}));
    let error = format!("{:?}", engine.refused(burst("hits.effect.json")));
    assert!(error.contains(HIT), "{error}");
    engine.call(burst(FIRE));
    step(&mut engine, 10);
    let of = |file: &str, ticks, flows| (None, file.to_owned(), ticks, flows);
    // Those of one go of steps count from its beginning, as one frame has them all.
    assert_eq!(
        playing(&mut engine),
        [of(FIRE, 10, true), of(HIT, 10, false)]
    );
    step(&mut engine, 10);
    assert_eq!(
        playing(&mut engine),
        [of(FIRE, 20, false), of(HIT, 20, false)]
    );
    // The one lives for 0.5 seconds, the other for 1 after its last 0.25.
    step(&mut engine, 12);
    assert_eq!(playing(&mut engine), [of(FIRE, 32, false)]);
    engine.call(json!({"do": "stop"}));
    assert_eq!(playing(&mut engine), []);
}

#[test]
fn far_effects_keep_their_place_and_go_with_their_cell() {
    let (mut engine, _dir) = engine();
    engine.call(json!({"do": "new_scene"}));
    let camera = engine.spawn(json!({"Camera3d": {}, "Transform": {"translation": [2000, 5, 0]}}));
    let cells = engine.spawn(json!({"Cells": {"size": 50, "reach": 60}}));
    let fire = json!({"do": "spawn", "parent": cells, "components": {"Effect": {"file": FIRE}, "Transform": {"translation": [2060, 1, 0]}}});
    let Reply::Spawned(fire) = engine.call(fire) else {
        panic!("it can be spawned");
    };
    engine.call(json!({"do": "pause"}));
    engine.call(json!({"do": "burst", "file": HIT, "at": [2070, 2, 3]}));
    let hit = (None, [2070.0, 2.0, 3.0]);
    let burning = (Some(fire), [2060.0, 1.0, 0.0]);
    // Past 2048 m the engine's zero moves.
    let rows = [
        (2000.0, vec![hit, burning]),
        (2090.0, vec![hit, burning]),
        (2500.0, vec![hit]),
        (2090.0, vec![hit, burning]),
    ];
    for (x, expected) in rows {
        engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": x}));
        step(&mut engine, 4);
        let mut playing: Vec<_> = (effects(&mut engine).playing.into_iter())
            .map(|one| (one.id, one.at))
            .collect();
        playing.sort_by_key(|(id, _)| *id);
        assert_eq!(playing, expected, "seen from {x}");
    }
    let moved = engine
        .0
        .world()
        .resource::<locus_engine::origin::Origin>()
        .0;
    assert_ne!(moved, bevy::math::Vec3::ZERO);
}
