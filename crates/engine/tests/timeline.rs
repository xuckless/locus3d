//! Timelines: what they do to a game, to the tick, and how they are looked at and made while editing.

mod common;
#[path = "common/ear.rs"]
mod ear;

use bevy::input::ButtonState;
use bevy::prelude::{GlobalTransform, Name};
use common::Engine;
use ear::Ear;
use locus_protocol::{CommandError, Id, Reply};
use serde_json::{Value, json};

fn field(engine: &mut Engine, id: Id, component: &str, path: &str) -> Value {
    let components = engine.get(id).components;
    components[component].pointer(path).unwrap().clone()
}

fn thousandths(engine: &mut Engine, id: Id) -> [i64; 3] {
    let at = field(engine, id, "Transform", "/translation");
    [0, 1, 2].map(|axis: usize| (at[axis].as_f64().unwrap() * 1000.0).round() as i64)
}

/// Where the cube is as it is seen.
fn seen(engine: &mut Engine) -> [i64; 3] {
    engine.0.update();
    let world = engine.0.world_mut();
    let mut named = world.query::<(&Name, &GlobalTransform)>();
    let mut named = named.iter(world);
    let (_, at) = named.find(|(name, _)| name.as_str() == "Cube").unwrap();
    let at = at.translation().to_array();
    at.map(|number| (number * 1000.0).round() as i64)
}

fn step(engine: &mut Engine, ticks: u32) {
    engine.call(json!({"do": "step", "ticks": ticks}));
}

fn keys(ease: &str, keys: &[(f32, Value)]) -> Value {
    let key =
        |(seconds, value): &(f32, Value)| json!({"seconds": seconds, "value": value, "ease": ease});
    keys.iter().map(key).collect()
}

fn numbers(numbers: &[f32]) -> Value {
    json!({"Numbers": numbers})
}

#[test]
fn a_game_is_changed_by_keys_to_the_tick() {
    let mut engine = Engine::new();
    let ear = Ear::new(&mut engine, &["open", "ended"]);
    let still = json!({"translation": [1, 0, 0]});
    let door = engine.spawn(json!({"Shape": {"Cuboid": {}}, "Transform": still}));
    let lamp = engine.spawn(json!({"PointLight": {"intensity": 5}, "Name": "Dark"}));
    let lift = engine.spawn(json!({
        "Shape": {"Cuboid": {"size": [2, 1, 2]}}, "RigidBody": "Kinematic", "Solid": {},
        "Transform": {"translation": [0, 0, -5]},
    }));
    let crate_on_it = engine.spawn(json!({
        "Shape": {"Cuboid": {"size": [0.5, 0.5, 0.5]}}, "RigidBody": "Dynamic", "Solid": {},
        "Transform": {"translation": [0, 0.75, -5]},
    }));
    let track = |entity: Id, component: &str, path: &str, keys: Value| json!({"entity": entity, "component": component, "path": path, "keys": keys});
    let second = 1.0 / 60.0;
    let tracks = json!([
        track(
            door,
            "Transform",
            "translation",
            keys(
                "Linear",
                &[
                    // They are put into their order.
                    (0.2, numbers(&[1.0, 1.2, 0.0])),
                    (0.0, numbers(&[1.0, 0.0, 0.0])),
                ]
            )
        ),
        track(
            lamp,
            "PointLight",
            "intensity",
            keys("Hold", &[(0.0, numbers(&[0.0])), (0.1, numbers(&[40.0]))])
        ),
        track(
            lamp,
            "Name",
            "",
            keys("Smooth", &[(0.1, json!({"Text": "Lit"}))])
        ),
        track(
            lift,
            "Transform",
            "translation.x",
            keys("Linear", &[(0.0, numbers(&[0.0])), (0.4, numbers(&[0.8]))])
        ),
    ]);
    let marks = json!([{"seconds": 0.1, "name": "open"}]);
    let reel = engine.spawn(json!({
        "Timeline": {"playing": true, "tracks": tracks, "marks": marks},
        "Connections": ear.connections(),
    }));
    let before = engine.scene();
    // Each time the same.
    for _ in 0..2 {
        engine.call(json!({"do": "pause"}));
        step(&mut engine, 1);
        assert_eq!(thousandths(&mut engine, door), [1000, 0, 0]);
        assert_eq!(
            field(&mut engine, lamp, "PointLight", "/intensity"),
            json!(0.0)
        );
        assert_eq!(field(&mut engine, lamp, "Name", ""), json!("Lit"));
        step(&mut engine, 5);
        assert_eq!(thousandths(&mut engine, door), [1000, 500, 0]);
        assert_eq!(
            field(&mut engine, lamp, "PointLight", "/intensity"),
            json!(0.0)
        );
        assert_eq!(field(&mut engine, reel, "Passed", "/ticks"), json!(5));
        step(&mut engine, 1);
        assert_eq!(
            field(&mut engine, lamp, "PointLight", "/intensity"),
            json!(40.0)
        );
        assert_eq!(ear.heard(&mut engine), format!("open:{}", reel.0));
        // The body goes by its velocity, and is where its keys have it all the same.
        let [x, ..] = thousandths(&mut engine, lift);
        assert!((x - (6.0 * second * 2000.0) as i64).abs() <= 1, "{x}");
        step(&mut engine, 18);
        assert_eq!(thousandths(&mut engine, door), [1000, 1200, 0]);
        let [x, ..] = thousandths(&mut engine, lift);
        assert!((x - 800).abs() <= 1, "{x}");
        let [x, ..] = thousandths(&mut engine, crate_on_it);
        assert!(x > 300, "it is taken along: {x}");
        step(&mut engine, 5);
        assert_eq!(
            ear.heard(&mut engine),
            format!("open:{0} ended:{0}", reel.0)
        );
        assert_eq!(
            field(&mut engine, reel, "Timeline", "/playing"),
            json!(false)
        );
        assert!(!engine.get(reel).components.contains_key("Passed"));
        let [x, ..] = thousandths(&mut engine, lift);
        assert!((x - 800).abs() <= 1, "it stays: {x}");
        engine.call(json!({"do": "stop"}));
        assert_eq!(engine.scene(), before);
    }

    // Looped, it begins again.
    engine.call(
        json!({"do": "set", "id": reel, "component": "Timeline", "path": "looped", "value": true}),
    );
    engine.call(json!({"do": "pause"}));
    step(&mut engine, 24 + 6);
    assert_eq!(thousandths(&mut engine, door), [1000, 500, 0]);
}

#[test]
fn a_moment_is_looked_at_and_changed_by_hand() {
    let mut engine = Engine::with_view();
    engine.call(json!({"do": "new_scene"}));
    let small = json!({"Cuboid": {"size": [0.25, 0.25, 0.25]}});
    let cube = engine
        .spawn(json!({"Name": "Cube", "Shape": small, "Transform": {"translation": [5, 0, 0]}}));
    let place = json!({"translation": [1, 2, 3]});
    let camera = engine.spawn(json!({"Camera3d": {}, "Transform": place, "Lens": {}}));
    let reel = engine.spawn(json!({"Timeline": {}}));
    let key = |entity: Id, seconds: f32| json!({"do": "key", "id": reel, "entity": entity, "seconds": seconds});
    let field_key = |entity: Id, seconds: f32, component: &str, path: &str, value: Value| {
        let mut key = key(entity, seconds);
        key["component"] = component.into();
        key["path"] = path.into();
        key["value"] = value;
        key
    };
    engine.call(key(cube, 0.0));
    engine.call(field_key(
        cube,
        2.0,
        "Transform",
        "translation",
        json!([0, 0, 0]),
    ));
    engine.call(field_key(camera, 0.0, "Lens", "fov", json!(20)));
    let scene = engine.scene();
    let history = engine.status().revision;

    engine.call(json!({"do": "seek", "id": reel, "seconds": 1}));
    assert_eq!(seen(&mut engine), [2500, 0, 0]);
    // Only to be looked at.
    assert_eq!(engine.scene(), scene);
    assert_eq!(engine.status().revision, history);
    engine.call(json!({"do": "seek", "id": reel}));
    assert_eq!(seen(&mut engine), [5000, 0, 0]);

    // The hand moves it from where it is seen, and that becomes a key of the moment.
    engine.call(json!({"do": "seek", "id": reel, "seconds": 2}));
    engine.call(json!({"do": "select", "ids": [cube]}));
    engine.call(json!({"do": "use_tool", "tool": "move"}));
    engine.0.update();
    engine.0.update();
    engine.point(690.0, 360.0);
    engine.0.update();
    engine.button(ButtonState::Pressed);
    for x in [700.0, 720.0, 740.0] {
        engine.point(x, 360.0);
        engine.0.update();
    }
    let [x, ..] = seen(&mut engine);
    assert!((50..2000).contains(&x), "no leap from where it stands: {x}");
    engine.button(ButtonState::Released);
    engine.0.update();
    let there = seen(&mut engine);
    assert!((there[0] - x).abs() < 5, "{there:?} and {x}");
    assert_eq!(
        thousandths(&mut engine, cube),
        [5000, 0, 0],
        "the scene stays"
    );
    let track = field(&mut engine, reel, "Timeline", "/tracks/0/keys");
    assert_eq!(track.as_array().unwrap().len(), 2);
    let at = track[1]["value"]["Numbers"][0].as_f64().unwrap();
    assert!((at * 1000.0 - there[0] as f64).abs() < 1.0);
    engine.call(json!({"do": "undo"}));
    assert_eq!(engine.scene(), scene);
    assert_eq!(seen(&mut engine), [0, 0, 0]);

    // So does a camera that is looked through, with one step for each drag.
    engine.call(json!({"do": "use_tool", "tool": "select"}));
    engine.call(field_key(
        camera,
        0.0,
        "Transform",
        "translation",
        json!([1, 2, 3]),
    ));
    engine.call(field_key(
        camera,
        2.0,
        "Transform",
        "translation",
        json!([1, 2, 9]),
    ));
    let scene = engine.scene();
    engine.call(json!({"do": "use_camera", "id": camera}));
    engine.0.update();
    let z = |engine: &mut Engine| (engine.eye().translation.z * 1000.0).round() as i64;
    assert_eq!(z(&mut engine), 9000);
    engine.point(600.0, 300.0);
    engine.button(ButtonState::Pressed);
    for _ in 0..5 {
        engine.motion(20.0, 0.0);
        engine.0.update();
    }
    engine.button(ButtonState::Released);
    engine.0.update();
    let eye = engine.eye().translation;
    assert_eq!(thousandths(&mut engine, camera), [1000, 2000, 3000]);
    let tracks = field(&mut engine, reel, "Timeline", "/tracks");
    let track = |path: &str| {
        let mut tracks = tracks.as_array().unwrap().iter();
        tracks
            .find(|track| track["entity"] == json!(camera) && track["path"] == path)
            .unwrap()
    };
    let last = &track("translation")["keys"][1]["value"]["Numbers"];
    assert!((last[2].as_f64().unwrap() as f32 - eye.z).abs() < 1e-3);
    // How it was turned was in no track yet.
    assert_eq!(track("rotation")["keys"].as_array().unwrap().len(), 1);
    engine.call(json!({"do": "undo"}));
    assert_eq!(engine.scene(), scene);
}

#[test]
fn keys_are_made_and_refused() {
    let mut engine = Engine::new();
    engine.call(json!({"do": "new_scene"}));
    let lamp = engine.spawn(json!({"PointLight": {"intensity": 5}, "Name": "Lamp"}));
    let reel = engine.spawn(json!({"Timeline": {}}));
    let key = |more: Value| {
        let mut key = json!({"do": "key", "id": reel, "entity": lamp, "seconds": 1});
        key.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        key
    };
    engine.call(key(json!({})));
    engine.call(key(
        json!({"seconds": 0, "component": "Transform", "path": "translation"}),
    ));
    engine.call(key(
        json!({"component": "Name", "path": "", "value": "Lit"}),
    ));
    engine.call(key(
        json!({"component": "Name", "path": "", "value": "Out"}),
    ));
    let tracks = field(&mut engine, reel, "Timeline", "/tracks");
    let rows: Vec<String> = (tracks.as_array().unwrap().iter())
        .map(|track| {
            let keys = track["keys"].as_array().unwrap().iter();
            let keys: Vec<String> = keys
                .map(|key| format!("{}={}", key["seconds"], key["value"]))
                .collect();
            format!("{}: {}", track["path"].as_str().unwrap(), keys.join(" "))
        })
        .collect();
    assert_eq!(
        rows,
        [
            r#"translation: 0.0={"Numbers":[0.0,0.0,0.0]} 1.0={"Numbers":[0.0,0.0,0.0]}"#,
            r#"rotation: 1.0={"Numbers":[0.0,0.0,0.0,1.0]}"#,
            r#": 1.0={"Text":"Out"}"#,
        ]
    );
    let one = |component: &str, path: &str, value: Value| {
        let track = json!({"entity": lamp, "component": component, "path": path, "keys": [{"seconds": 0, "value": value}]});
        json!({"do": "insert", "id": reel, "components": {"Timeline": {"tracks": [track]}}})
    };
    for (command, why) in [
        (key(json!({"seconds": -1})), "seconds"),
        (key(json!({"component": "Lens"})), "go together"),
        (key(json!({"value": 1})), "needs the"),
        (
            key(json!({"component": "Transform", "path": "place"})),
            "no field",
        ),
        (
            key(json!({"component": "PointLight", "path": "intensity", "value": "much"})),
            "expected",
        ),
        (
            one("PointLight", "intensity", json!({"Text": "much"})),
            "Numbers([5.0])",
        ),
        (one("Transform", "translation", numbers(&[1.0])), "expected"),
        (one("Transform", "place", numbers(&[1.0])), "no field"),
        (json!({"do": "seek", "id": reel, "seconds": -1}), "seconds"),
    ] {
        let refused = engine.refused(command.clone());
        assert!(
            matches!(&refused, CommandError::BadValue(text) if text.contains(why)),
            "{command}: {refused:?}"
        );
    }
    assert!(matches!(
        engine.refused(one("Pointlight", "", json!({"Is": true}))),
        CommandError::NoType { .. }
    ));
    assert_eq!(
        engine.refused(json!({"do": "seek", "id": lamp})),
        CommandError::NoComponent("Timeline".into())
    );

    // In a scene that is put into another, it moves what came with it.
    engine.call(json!({"do": "undo"}));
    let dir = tempfile::tempdir().unwrap();
    engine
        .0
        .insert_resource(locus_engine::script::Project(dir.path().into()));
    let packed = engine.call(json!({"do": "pack", "ids": [lamp, reel], "file": "scenes/set.bsn"}));
    assert!(matches!(packed, Reply::Spawned(_)), "{packed:?}");
    let scene = engine.scene();
    let has = |component: &str| {
        let mut all = scene.iter();
        all.find(|entity| entity.components.contains_key(component))
            .unwrap()
    };
    let entity = &has("Timeline").components["Timeline"]["tracks"][0]["entity"];
    assert_eq!(*entity, json!(has("PointLight").id));
}
