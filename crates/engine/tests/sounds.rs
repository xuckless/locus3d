//! Sounds: which files are taken, what plays and how loud it is by the ticks, and what is to be heard of it, in a recording.
//! Nothing here plays aloud.

mod common;

use std::fs;
use std::path::Path;

use common::Engine;
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use locus_engine::script::Project;
use locus_protocol::{Bus, CommandError, Id, Mode, Reply, Sounds};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Half a second of a tone with many overtones, so that a wall has something to take.
const TONE: &str = "sounds/tone.wav";
const HERTZ: f32 = 300.0;

fn put(project: &Path, file: &str, seconds: f32) {
    let file = project.join("assets").join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let spec = WavSpec {
        channels: 1,
        sample_rate: 24_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut wav = WavWriter::create(file, spec).unwrap();
    for sample in 0..(seconds * 24_000.0) as u32 {
        let turn = (sample as f32 * HERTZ / 24_000.0).fract();
        wav.write_sample(if turn < 0.5 { 12_000_i16 } else { -12_000 })
            .unwrap();
    }
    wav.finalize().unwrap();
}

/// With a camera in the middle that looks along -Z.
fn engine() -> (Engine, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), TONE, 0.5);
    let path = dir.path().to_path_buf();
    let mut engine = Engine::with(move |app| {
        app.insert_resource(Project(path));
    });
    engine.call(json!({"do": "new_scene"}));
    engine.spawn(json!({"Camera3d": {}}));
    (engine, dir)
}

fn sounds(engine: &mut Engine) -> Sounds {
    match engine.call(json!({"do": "sounds"})) {
        Reply::Sounds(sounds) => sounds,
        other => panic!("{other:?}"),
    }
}

fn step(engine: &mut Engine, ticks: u32) {
    engine.call(json!({"do": "step", "ticks": ticks}));
}

/// How strong the left and the right side are, and how often a second it goes up and down.
fn heard(file: &Path) -> (f32, f32, f32) {
    let mut wav = WavReader::open(file).unwrap();
    let samples: Vec<f32> = wav
        .samples::<i16>()
        .map(|s| f32::from(s.unwrap()))
        .collect();
    let side = |side: usize| samples.iter().skip(side).step_by(2).copied();
    let strength =
        |of: usize| (side(of).map(|s| s * s).sum::<f32>() * 2.0 / samples.len() as f32).sqrt();
    let left: Vec<f32> = side(0).collect();
    let turns = left
        .windows(2)
        .filter(|two| two[0] < 0.0 && two[1] >= 0.0)
        .count();
    let seconds = left.len() as f32 / wav.spec().sample_rate as f32;
    (strength(0), strength(1), turns as f32 / seconds)
}

#[test]
fn what_can_not_be_played_is_refused_with_what_would_be_right() {
    let (mut engine, dir) = engine();
    fs::write(dir.path().join("assets/sounds/text.wav"), "no sound").unwrap();
    let rows = [
        (json!({"file": "sounds/ton.wav"}), TONE),
        (json!({"file": "../tone.wav"}), "assets directory"),
        (json!({"file": "sounds/tone.mp3"}), "WAV, OGG or FLAC"),
        (json!({"file": "sounds/text.wav"}), "sounds/text.wav"),
        (json!({"file": TONE, "volume": 2}), "from 0 to 1"),
        (json!({"file": TONE, "pitch": 0}), "0.05"),
        (json!({"file": TONE, "chance": -1}), "from 0 to 1"),
        (json!({"file": TONE, "reach": -1}), "metres"),
        (json!({"file": TONE, "bus": "Speech"}), "Voices"),
    ];
    for (sound, right) in rows {
        let error = engine
            .refused(json!({"do": "spawn", "components": {"Sound": sound}}))
            .to_string();
        assert!(error.contains(right), "{sound}: {error}");
    }
    let play = json!({"do": "play_sound", "file": TONE});
    assert_eq!(engine.refused(play), CommandError::WrongMode(Mode::Edit));
    let sound = engine.spawn(json!({"Sound": {"file": TONE}}));
    let [text, tone] = &sounds(&mut engine).files[..] else {
        panic!("two files");
    };
    assert!(text.error.is_some() && tone.error.is_none());
    assert_eq!(
        (tone.seconds, &tone.entities[..]),
        (Some(0.5), &[sound][..])
    );
    engine.enter(Mode::Paused);
    let rows = [
        (json!({"do": "play_sound", "file": "sounds/ton.wav"}), TONE),
        (
            json!({"do": "play_sound", "file": TONE, "with": {"loud": 1}}),
            "loud",
        ),
        (
            json!({"do": "set_volume", "bus": "Music", "volume": 3}),
            "from 0 to 1",
        ),
    ];
    for (command, right) in rows {
        let error = engine.refused(command.clone()).to_string();
        assert!(error.contains(right), "{command}: {error}");
    }
}

#[test]
fn what_plays_goes_by_the_ticks() {
    let (mut engine, _dir) = engine();
    let at = |z: f32, sound: Value| {
        let mut sound = sound;
        sound["file"] = json!(TONE);
        json!({"Sound": sound, "Transform": {"translation": [0, 0, z]}})
    };
    let near = engine.spawn(at(-2.0, json!({"looped": true, "reach": 30})));
    let far = engine.spawn(at(-10.0, json!({"looped": true, "reach": 30, "pitch": 2})));
    let gone = engine.spawn(at(-40.0, json!({"looped": true, "reach": 30})));
    let music = engine.spawn(at(
        -40.0,
        json!({"reach": 0, "volume": 0.5, "bus": "Music"}),
    ));
    let waits = engine.spawn(at(-2.0, json!({"when": "rang"})));
    engine.enter(Mode::Paused);
    let now = |engine: &mut Engine| -> Vec<(Option<Id>, u32, f32)> {
        let all = sounds(engine).playing.into_iter();
        all.map(|one| (one.id, (one.seconds * 60.0).round() as u32, one.loudness))
            .collect()
    };
    step(&mut engine, 12);
    let playing = now(&mut engine);
    let ids: Vec<_> = playing.iter().map(|one| one.0.unwrap()).collect();
    assert_eq!(ids, [near, far, gone, music]);
    let ticks: Vec<u32> = playing.iter().map(|one| one.1).collect();
    assert_eq!(ticks, [12, 24, 12, 12]);
    // With all of its volume within a fifteenth of its reach, a fifth of that or less five times as far, and none beyond it.
    assert_eq!((playing[2].2, playing[3].2), (0.0, 0.5));
    assert!(playing[0].2 > 0.999, "{}", playing[0].2);
    assert!((0.15..0.2).contains(&playing[1].2), "{}", playing[1].2);
    engine.call(json!({"do": "emit", "id": waits, "signal": "rang"}));
    engine.call(
        json!({"do": "play_sound", "file": TONE, "at": [0, 0, -2], "with": {"volume": 0.25}}),
    );
    step(&mut engine, 10);
    let playing = now(&mut engine);
    assert_eq!((playing[4].0, playing[4].1), (Some(waits), 10));
    assert_eq!((playing[5].0, playing[5].1), (None, 10));
    assert!((playing[5].2 / playing[4].2 - 0.25).abs() < 1e-3);
    // Two are over in half a second; one that is looped begins again.
    step(&mut engine, 25);
    let ids: Vec<_> = now(&mut engine).iter().map(|one| one.0).collect();
    assert_eq!(ids, [Some(near), Some(far), Some(gone)]);
    engine
        .call(json!({"do": "set", "id": near, "component": "Sound", "path": "on", "value": false}));
    step(&mut engine, 1);
    assert_eq!(now(&mut engine).len(), 2);
    engine.call(json!({"do": "stop"}));
    assert_eq!(now(&mut engine), []);
}

#[test]
fn it_is_heard_from_where_it_is() {
    let wall = json!({"Shape": {"Cuboid": {"size": [0.2, 6, 6]}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": [2, 0, 0]}});
    let volume = |bus: Bus| json!({"do": "set_volume", "bus": bus, "volume": 0});
    let right = json!({});
    let rows = [
        ("right", 4.0, right.clone(), None, None),
        ("left", -4.0, right.clone(), None, None),
        (
            "behind a wall",
            4.0,
            right.clone(),
            Some(wall.clone()),
            None,
        ),
        (
            "through a wall",
            4.0,
            json!({"muffles": false}),
            Some(wall),
            None,
        ),
        ("everywhere", 4.0, json!({"reach": 0}), None, None),
        ("higher", 4.0, json!({"reach": 0, "pitch": 2}), None, None),
        ("quieter", 4.0, json!({"volume": 0.25}), None, None),
        (
            "other bus",
            4.0,
            right.clone(),
            None,
            Some(volume(Bus::Music)),
        ),
        (
            "own bus",
            4.0,
            right.clone(),
            None,
            Some(volume(Bus::Effects)),
        ),
        ("all", 4.0, right, None, Some(volume(Bus::All))),
    ];
    let mut all = Vec::new();
    for (name, x, sound, wall, command) in rows {
        let (mut engine, dir) = engine();
        if let Some(wall) = wall {
            engine.spawn(wall);
        }
        let mut sound = sound;
        (sound["file"], sound["looped"]) = (json!(TONE), json!(true));
        engine.spawn(json!({"Sound": sound, "Transform": {"translation": [x, 0, 0]}}));
        let file = dir.path().join("heard.wav");
        engine.enter(Mode::Paused);
        if let Some(command) = command {
            engine.call(command);
        }
        engine.call(json!({"do": "record_sound", "path": file}));
        step(&mut engine, 60);
        engine.call(json!({"do": "record_sound"}));
        let wav = WavReader::open(&file).unwrap();
        assert_eq!(wav.duration(), 48_000, "{name}: a second");
        all.push((name, heard(&file)));
    }
    let of = |name: &str| all.iter().find(|row| row.0 == name).unwrap().1;
    let (left, right, _) = of("right");
    assert!(right > 1.3 * left && left > 50.0, "{all:?}");
    let mirrored = of("left");
    assert!(mirrored.0 > 1.3 * mirrored.1, "{all:?}");
    assert!(of("behind a wall").1 < 0.6 * right, "{all:?}");
    assert_eq!(of("through a wall"), of("right"));
    let everywhere = of("everywhere");
    assert_eq!(everywhere.0, everywhere.1);
    assert!((everywhere.2 - HERTZ).abs() < 0.05 * HERTZ, "{all:?}");
    assert!(
        (of("higher").2 - 2.0 * HERTZ).abs() < 0.1 * HERTZ,
        "{all:?}"
    );
    let quieter = of("quieter").1 / right;
    assert!((0.2..0.3).contains(&quieter), "{all:?}");
    assert_eq!(of("other bus"), of("right"));
    for silent in ["own bus", "all"] {
        // The volume goes down within some milliseconds.
        assert!(of(silent).1 < 0.05 * right, "{silent}: {all:?}");
    }
}

/// What it says of a strike is what a sound and an effect of the same entity need, without a script.
#[test]
fn what_falls_strikes_and_is_heard() {
    let fall = |height: f32, x: f32| {
        let (mut engine, dir) = engine();
        fs::create_dir(dir.path().join("scripts")).unwrap();
        let script = r#"import { set, type Id } from "locus";
            export function tick(): void {}
            const all: unknown[] = [];
            export function struck(self: Id, data: unknown): void { all.push(data); set(self, "Name", JSON.stringify(all)); }"#;
        fs::write(dir.path().join("scripts/ear.ts"), script).unwrap();
        fs::write(
            dir.path().join("assets/dust.effect.json"),
            r#"{"parts": [{"burst": 5}]}"#,
        )
        .unwrap();
        let ear = engine.spawn(json!({"Name": "[]", "Script": {"file": "scripts/ear.ts"}}));
        let floor = engine.spawn(json!({"Shape": {"Cuboid": {"size": [9, 1, 9]}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": [x, -0.5, 0]}}));
        let ball = engine.spawn(json!({
            "Shape": {"Sphere": {"radius": 0.5}}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Mass": 2.0,
            "Transform": {"translation": [x, height + 0.5, 0]},
            "Sound": {"file": TONE, "when": "struck", "reach": 0}, "Effect": {"file": "dust.effect.json", "when": "struck"},
            "Connections": [{"signal": "struck", "target": ear, "function": "struck"}],
        }));
        engine.enter(Mode::Paused);
        let mut loudness = 0.0_f32;
        let mut bursts = Vec::new();
        for _ in 0..90 {
            step(&mut engine, 1);
            let playing = sounds(&mut engine).playing;
            loudness = playing
                .iter()
                .fold(loudness, |most, one| most.max(one.loudness));
            let Reply::Effects(effects) = engine.call(json!({"do": "effects"})) else {
                panic!("effects");
            };
            bursts.extend(effects.playing.into_iter().map(|one| one.at));
        }
        let strikes = engine.get(ear).components["Name"].clone();
        let strikes: Vec<Value> = serde_json::from_str(strikes.as_str().unwrap()).unwrap();
        (strikes, loudness, bursts, floor, ball)
    };
    let (strikes, loudness, bursts, floor, _) = fall(0.8, 3.0);
    let [strike] = &strikes[..] else {
        panic!("one: {strikes:?}");
    };
    assert_eq!(
        (&strike["entity"], &strike["bone"]),
        (&json!(floor), &Value::Null)
    );
    let number = |value: &Value| value.as_f64().unwrap() as f32;
    // From 0.8 metres it comes down with 3.96, and has the 2 kg of the ball times that taken, and some of its weight.
    assert!((number(&strike["speed"]) - 3.96).abs() < 0.2, "{strike}");
    assert!((number(&strike["impulse"]) - 7.9).abs() < 1.6, "{strike}");
    assert!(
        (number(&strike["normal"][1]) - 1.0).abs() < 1e-3,
        "{strike}"
    );
    let place = [0, 1, 2].map(|axis| number(&strike["place"][axis]));
    assert!(
        (place[0] - 3.0).abs() < 0.01 && place[1].abs() < 0.05,
        "{strike}"
    );
    assert!(
        (loudness - number(&strike["speed"]) / 5.0).abs() < 1e-3,
        "{loudness}"
    );
    assert_eq!(bursts[0], place);
    assert_eq!(fall(0.8, 3.0).0, strikes, "the same again");
    // Put down gently it strikes nothing.
    assert_eq!(fall(0.02, 3.0).0, Vec::<Value>::new());
}

#[test]
fn what_plays_goes_on_in_a_loaded_game() {
    let (mut engine, dir) = engine();
    let at = |sound: Value| json!({"Sound": sound, "Transform": {"translation": [0, 0, -2]}});
    // The first is looped, the second plays once and is over soon, the third waits.
    engine.spawn(at(json!({"file": TONE, "looped": true, "chance": 0.5})));
    engine.spawn(at(json!({"file": TONE, "pitch": 4})));
    engine.spawn(at(json!({"file": TONE, "when": "rang"})));
    engine.call(json!({"do": "save", "path": dir.path().join("main.bsn")}));
    let music = json!({"do": "set_volume", "bus": "Music", "volume": 0.5});
    let replay = dir.path().join("a.replay.jsonl");
    engine.call(json!({"do": "record", "path": replay}));
    step(&mut engine, 12);
    engine.call(music);
    engine.call(json!({"do": "play_sound", "file": TONE, "at": [3, 0, 0]}));
    step(&mut engine, 3);
    engine.call(json!({"do": "save_game", "name": "a"}));
    let saved = sounds(&mut engine);
    assert_eq!(saved.playing.len(), 2);
    step(&mut engine, 10);
    let later = sounds(&mut engine);
    step(&mut engine, 40);
    assert_eq!(sounds(&mut engine).playing.len(), 1);

    engine.call(json!({"do": "record_sound", "path": dir.path().join("a.wav")}));
    engine.call(json!({"do": "load_game", "name": "a"}));
    assert_eq!(sounds(&mut engine), saved);
    step(&mut engine, 10);
    assert_eq!(sounds(&mut engine), later);
    engine.call(json!({"do": "record_sound"}));
    let wav = WavReader::open(dir.path().join("a.wav")).unwrap();
    assert_eq!(wav.duration(), 48_000 / 60 * 10, "ten ticks, and no gap");

    engine.call(json!({"do": "stop"}));
    let replayed = engine.call(json!({"do": "replay", "path": replay}));
    assert!(
        matches!(&replayed, Reply::Replayed(replayed) if replayed.same == Some(true)),
        "{replayed:?}"
    );
    assert_eq!(sounds(&mut engine), later);
}
