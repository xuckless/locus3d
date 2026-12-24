//! Chains of bones that swing: where they come to rest, what they keep out of, and that they are the same in every run.

mod common;
#[path = "common/model.rs"]
mod model;

use bevy::math::{Quat, Vec3, vec3};
use bevy::prelude::{GlobalTransform, Name};
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::Id;
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Which way the tail goes as it is made: along Z in the file, whose models look that way and not along -Z.
const BACK: Vec3 = Vec3::NEG_Z;
/// How long each of its three bones is; and the ball that the rump may have below them, as the file has it.
const LINK: f32 = 0.2;
const BALL: (Vec3, f32) = (vec3(0.0, -0.35, 0.2), 0.15);

struct Stage {
    engine: Engine,
    _dir: TempDir,
    animal: Id,
}

impl Stage {
    /// An animal with a level tail, two metres high.
    fn new(chain: &Value, has_ball: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (middle, radius) = BALL;
        let ball =
            json!({"At": {"shape": {"Sphere": {"radius": radius}}, "center": middle.to_array()}});
        let own = if has_ball {
            json!({"Solid": ball})
        } else {
            json!({})
        };
        let bones = json!([
            {"name": "Rump", "translation": [0, 2, 0], "children": [1], "extras": {"locus": own}},
            {"name": "One", "children": [2]},
            {"name": "Two", "translation": [0, 0, LINK], "children": [3]},
            {"name": "Three", "translation": [0, 0, LINK]},
        ]);
        put(
            dir.path(),
            "animal.glb",
            &glb(bones, json!({"skins": [{"joints": [0, 1, 2, 3]}]})),
        );
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(dir.path().into()));
        let mut chain = chain.clone();
        chain["bone"] = json!("One");
        let animal = engine.spawn(json!({"Model": "animal.glb", "Jiggle": {"chains": [chain]}}));
        Self {
            engine,
            _dir: dir,
            animal,
        }
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
        self.engine.0.update();
    }

    fn put(&mut self, x: f32) {
        let animal = self.animal;
        self.engine.call(json!({"do": "set", "id": animal, "component": "Transform", "path": "translation.x", "value": x}));
    }

    /// Where the bones of the tail end, seen from where it begins.
    fn tail(&mut self) -> [Vec3; 3] {
        let world = self.engine.0.world_mut();
        let mut places = world.query::<(&Name, &GlobalTransform)>();
        let [one, two, three] = ["One", "Two", "Three"].map(|bone| {
            let mut all = places.iter(world);
            *all.find(|(name, _)| name.as_str() == bone).unwrap().1
        });
        let end = three.transform_point(Vec3::Z * LINK);
        [two.translation(), three.translation(), end].map(|place| place - one.translation())
    }
}

fn straight(way: Vec3) -> [Vec3; 3] {
    [1.0, 2.0, 3.0].map(|links| way * links * LINK)
}

fn apart(one: [Vec3; 3], other: [Vec3; 3]) -> f32 {
    let far = one.iter().zip(other).map(|(a, b)| a.distance(b));
    far.fold(0.0, f32::max)
}

#[test]
fn it_comes_to_rest_where_its_spring_and_its_weight_have_it() {
    let rope = json!({"swings": 0, "bend": 180});
    let rows = [
        // It gives way when it is moved, and by how much it may in the end be off.
        (json!({"swings": 1, "gravity": 0}), BACK, 0.05, 1e-3),
        (json!({"swings": 15}), BACK, 0.0, 0.05),
        (rope, Vec3::NEG_Y, 0.05, 0.02),
    ];
    for (chain, rest, gives, near) in rows {
        let rest = straight(rest);
        let mut stage = Stage::new(&chain, false);
        stage.engine.call(json!({"do": "pause"}));
        stage.step(1);
        let now = stage.tail();
        assert!(apart(now, straight(BACK)) < 0.02, "{chain}: {now:?}");
        stage.step(600);
        let mut most = 0.0_f32;
        for tick in 1..=30 {
            stage.put(tick as f32 * 0.05);
            stage.step(1);
            most = most.max(apart(stage.tail(), rest));
        }
        assert!(most >= gives, "{chain}: {most}");
        stage.step(600);
        let now = stage.tail();
        assert!(apart(now, rest) < near, "{chain}: {now:?}");
        // It was put somewhere else, and hangs as it did.
        stage.put(500.0);
        stage.step(1);
        assert!(apart(stage.tail(), now) < 1e-3, "{chain}");
        let animal = stage.animal;
        stage
            .engine
            .call(json!({"do": "remove", "id": animal, "components": ["Jiggle"]}));
        stage.step(1);
        assert!(apart(stage.tail(), straight(BACK)) < 1e-4, "{chain}");
    }
}

#[test]
fn it_keeps_off_the_body_and_the_ground_and_bends_no_farther_than_it_may() {
    let floor = json!({"Shape": {"Cuboid": {"size": [40, 1, 40]}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": [0, 1.2, 0]}});
    // The floor is as far below the tail as this.
    let below = 0.3;
    for (has_ball, has_floor, bend) in [
        (true, false, 180.0),
        (false, true, 180.0),
        (false, false, 25.0),
    ] {
        let mut stage = Stage::new(
            &json!({"swings": 0, "bend": bend, "radius": 0.03}),
            has_ball,
        );
        if has_floor {
            stage.engine.spawn(floor.clone());
        }
        stage.engine.call(json!({"do": "pause"}));
        let mut lowest = 0.0_f32;
        for tick in 0..240 {
            stage.put((tick as f32 * 0.1).sin() * 0.2);
            stage.step(1);
            let tail = stage.tail();
            let mut before = (Vec3::ZERO, BACK);
            for end in tail {
                lowest = lowest.min(end.y);
                let way = (end - before.0).normalize();
                let turned = Quat::from_rotation_arc(before.1, way).to_axis_angle().1;
                assert!(turned.to_degrees() < bend + 0.5, "{tail:?}");
                before = (end, way);
                let (middle, radius) = BALL;
                let middle = middle * vec3(-1.0, 1.0, -1.0);
                assert!(!has_ball || end.distance(middle) > radius, "{tail:?}");
                assert!(!has_floor || end.y > -below, "{tail:?}");
            }
        }
        assert!(lowest < -0.2, "it fell: {lowest}");
    }
}

#[test]
fn a_still_one_is_woken_and_one_far_from_the_camera_goes_with_the_animation() {
    let mut stage = Stage::new(&json!({"swings": 1, "gravity": 0}), false);
    let ball = stage.engine.spawn(json!({"Shape": {"Sphere": {"radius": 0.2}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": [5, 2, -0.4]}}));
    let eye = stage.engine.spawn(json!({"Camera3d": {}}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(600);
    let still = stage.tail();
    stage.step(1);
    assert_eq!(stage.tail(), still);
    let put = |stage: &mut Stage, id: Id, to: Value| {
        stage.engine.call(json!({"do": "set", "id": id, "component": "Transform", "path": "translation", "value": to}));
    };
    put(&mut stage, ball, json!([0.05, 2, -0.55]));
    stage.step(60);
    let pushed = stage.tail();
    assert!(apart(pushed, still) > 0.05, "{pushed:?}");
    put(&mut stage, eye, json!([0, 0, 100]));
    stage.step(1);
    assert!(apart(stage.tail(), straight(BACK)) < 1e-4);
}

#[test]
fn the_same_moves_have_it_swing_the_same() {
    let swing = || {
        let mut stage = Stage::new(&json!({}), true);
        stage.engine.call(json!({"do": "pause"}));
        (0..60)
            .map(|tick| {
                stage.put((tick as f32 * 0.2).sin());
                stage.step(1);
                stage.tail().map(|end| end.to_array().map(f32::to_bits))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(swing(), swing());
}

#[test]
fn chains_that_can_not_be_are_refused() {
    let mut stage = Stage::new(&json!({}), false);
    let animal = stage.animal;
    for (chain, reason) in [
        (json!({"bone": "Tail"}), "no bone \"Tail\""),
        (json!({"bone": "One", "damping": 2}), "from 0 to 1"),
        (json!({"bone": "One", "bend": 200}), "180 degrees"),
    ] {
        let insert =
            json!({"do": "insert", "id": animal, "components": {"Jiggle": {"chains": [chain]}}});
        let error = stage.engine.refused(insert).to_string();
        assert!(error.contains(reason), "{error}");
    }
}
