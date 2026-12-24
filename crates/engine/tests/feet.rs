//! Feet on uneven ground: where they, the hips and the knees are, and that nothing jumps from one tick to the next.

mod common;
#[path = "common/model.rs"]
mod model;

use bevy::math::{Affine3A, Quat, Vec3};
use bevy::prelude::{GlobalTransform, Name};
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::Id;
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Rigify's names. The hips are at 1 m and the ankles at 5 cm, each knee a little ahead of the line between them.
fn legs() -> Vec<u8> {
    let bone = |name: &str, place: [f32; 3], children: &[u32]| json!({"name": name, "translation": place, "children": children});
    glb(
        json!([
            bone("DEF-spine", [0.0, 1.0, 0.0], &[1, 4]),
            bone("DEF-thigh.L", [0.1, 0.0, 0.0], &[2]),
            bone("DEF-shin.L", [0.0, -0.5, 0.03], &[3]),
            {"name": "DEF-foot.L", "translation": [0.0, -0.45, -0.03]},
            bone("DEF-thigh.R", [-0.1, 0.0, 0.0], &[5]),
            bone("DEF-shin.R", [0.0, -0.5, 0.03], &[6]),
            {"name": "DEF-foot.R", "translation": [0.0, -0.45, -0.03]},
        ]),
        json!({}),
    )
}

struct Stage {
    engine: Engine,
    _dir: TempDir,
    walker: Id,
}

impl Stage {
    fn new(feet: Value, grounds: &[Value]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "legs.glb", &legs());
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(dir.path().into()));
        for place in grounds {
            engine.spawn(json!({"Solid": {"Of": {"Cuboid": {"size": [2, 2, 2]}}}, "RigidBody": "Static", "Transform": place}));
        }
        let walker = engine.spawn(json!({"Model": "legs.glb", "Feet": feet}));
        engine.call(json!({"do": "pause"}));
        Self {
            engine,
            _dir: dir,
            walker,
        }
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
        self.engine.0.update();
    }

    fn place(&mut self, bone: &str) -> Affine3A {
        let mut places = self
            .engine
            .0
            .world_mut()
            .query::<(&Name, &GlobalTransform)>();
        let found = places
            .iter(self.engine.0.world())
            .find(|(name, _)| name.as_str() == bone);
        found.unwrap().1.affine()
    }

    /// In the world, a bone of the left leg first.
    fn heights(&mut self) -> [f32; 3] {
        ["DEF-spine", "DEF-foot.L", "DEF-foot.R"].map(|bone| self.place(bone).translation.y)
    }

    fn turned(&mut self, bone: &str) -> Quat {
        self.place(bone).to_scale_rotation_translation().1
    }
}

/// A block of 2 m whose top is at this height, on the left (-X) or the right of the middle.
fn block(side: f32, top: f32) -> Value {
    json!({"translation": [side, top - 1.0, 0]})
}

/// A block that is turned about X, whose top goes through the origin.
fn slope(degrees: f32) -> Value {
    let turn = Quat::from_rotation_x(degrees.to_radians());
    json!({"translation": (turn * Vec3::NEG_Y).to_array(), "rotation": turn.to_array()})
}

#[test]
fn feet_go_where_the_ground_is() {
    let raised = |degrees: f32| 0.05 / degrees.to_radians().cos();
    // The ground; the heights of the hips, the left and the right foot; and how far the feet are turned.
    let rows = [
        (
            "level",
            vec![block(-1.0, 0.0), block(1.0, 0.0)],
            [1.0, 0.05, 0.05],
            0.0,
        ),
        (
            "a step up",
            vec![block(-1.0, 0.2), block(1.0, 0.0)],
            [1.0, 0.25, 0.05],
            0.0,
        ),
        (
            "a step down",
            vec![block(-1.0, -0.2), block(1.0, 0.0)],
            [0.8, -0.15, 0.05],
            0.0,
        ),
        (
            "too deep",
            vec![block(-1.0, -0.5), block(1.0, 0.0)],
            [1.0, 0.05, 0.05],
            0.0,
        ),
        (
            "too high",
            vec![block(-1.0, 0.5), block(1.0, 0.0)],
            [1.0, 0.05, 0.05],
            0.0,
        ),
        ("nothing", vec![], [1.0, 0.05, 0.05], 0.0),
        (
            "a slope",
            vec![slope(20.0)],
            [1.0, raised(20.0), raised(20.0)],
            20.0,
        ),
        (
            "too steep",
            vec![slope(50.0)],
            [1.0, raised(40.0), raised(40.0)],
            40.0,
        ),
    ];
    for (what, grounds, heights, turned) in rows {
        let mut stage = Stage::new(json!({}), &grounds);
        stage.step(60);
        let found = stage.heights();
        let off = found.iter().zip(heights).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 0.001, "{what}: {found:?}");
        for side in ["L", "R"] {
            // The model is turned to the front of the engine; its bones are not turned in it.
            let turn = stage.turned(&format!("DEF-foot.{side}"))
                * Quat::from_rotation_y(std::f32::consts::PI).inverse();
            let angle = turn.angle_between(Quat::IDENTITY).to_degrees();
            assert!((angle - turned).abs() < 0.1, "{what}: {angle}");
            // The bones are as long as they were, and the knee is ahead, at -Z.
            let [thigh, shin, foot] = ["thigh", "shin", "foot"]
                .map(|bone| Vec3::from(stage.place(&format!("DEF-{bone}.{side}")).translation));
            let long = f32::hypot(0.5, 0.03);
            assert!((thigh.distance(shin) - long).abs() < 0.001, "{what}");
            assert!(
                (shin.distance(foot) - f32::hypot(0.45, 0.03)).abs() < 0.001,
                "{what}"
            );
            assert!(shin.z < (thigh.z + foot.z) / 2.0, "{what}: {shin}");
        }
        // It is worked out anew in every tick: nothing adds up.
        stage.step(30);
        let later = stage.heights();
        assert!(
            later.iter().zip(found).all(|(a, b)| (a - b).abs() < 1e-4),
            "{what}: {later:?}"
        );
        let walker = stage.walker;
        stage
            .engine
            .call(json!({"do": "remove", "id": walker, "components": ["Feet"]}));
        stage.step(1);
        let rest = stage.heights();
        assert!(
            rest.iter()
                .zip([1.0, 0.05, 0.05])
                .all(|(a, b)| (a - b).abs() < 1e-4),
            "{what}: {rest:?}"
        );
    }
}

#[test]
fn feet_go_over_an_edge_without_a_jump() {
    // A step of 20 cm that begins at z = -1, under both feet, walked up to at 2 m a second.
    let high = json!({"translation": [0, -0.8, -2]});
    let low = json!({"translation": [0, -1, 0]});
    let mut stage = Stage::new(json!({}), &[high, low]);
    stage.step(1);
    let mut before = stage.heights();
    let mut most = 0.0_f32;
    for tick in 1..60 {
        let z = -2.0 * tick as f32 / 60.0;
        let walker = stage.walker;
        stage.engine.call(json!({"do": "set", "id": walker, "component": "Transform", "path": "translation.z", "value": z}));
        stage.step(1);
        let now = stage.heights();
        most = now
            .iter()
            .zip(before)
            .map(|(now, before)| (now - before).abs())
            .fold(most, f32::max);
        before = now;
    }
    assert!(
        (before[1] - 0.25).abs() < 0.001 && (before[2] - 0.25).abs() < 0.001,
        "{before:?}"
    );
    assert!((0.02..0.026).contains(&most), "{most}");
}

#[test]
fn feet_that_are_not_there_are_refused() {
    let mut stage = Stage::new(json!({}), &[]);
    stage.engine.call(json!({"do": "stop"}));
    let walker = stage.walker;
    let feet = |feet: Value| json!({"do": "insert", "id": walker, "components": {"Feet": feet}});
    let rows = [
        (
            feet(json!({"hips": "Hips"})),
            r#"no "Hips"; it has ["DEF-foot.L""#,
        ),
        (
            feet(json!({"legs": [{"thigh": "DEF-thigh.L", "shin": "Shin", "foot": "DEF-foot.L"}]})),
            r#"no "Shin""#,
        ),
        (feet(json!({"steepest": 90})), "90 degrees"),
    ];
    for (command, reason) in rows {
        let error = stage.engine.refused(command).to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    }
}
