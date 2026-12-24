//! Animations: which pose a model is in at which tick, what of it lasts, and what is refused.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;

use bevy::mesh::morph::MorphWeights;
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Reply};
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// An arm with a hand, and a face with one shape. Slide moves the arm from x = -1 to 1 in one and a half seconds, Smile
/// does so with the hand, in one jump at the end, and brings the shape to 1.5.
fn puppet() -> Vec<u8> {
    let track =
        |node, path, sampler| json!({"target": {"node": node, "path": path}, "sampler": sampler});
    let keys = |form, output| json!({"input": 3, "output": output, "interpolation": form});
    glb(
        json!([
            {"name": "Arm", "translation": [5, 0, 0], "children": [1]},
            {"name": "Hand", "mesh": 0, "translation": [0, 9, 0], "extras": {"locus": {"RigidBody": "Kinematic", "Solid": "AsSeen"}}},
            {"name": "Face", "mesh": 1},
        ]),
        json!({
            "meshes": [
                {"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]},
                {"primitives": [{"attributes": {"POSITION": 0}, "indices": 2, "targets": [{"POSITION": 0}]}], "weights": [0.25]},
            ],
            "animations": [
                {"name": "Slide", "channels": [track(0, "translation", 0)], "samplers": [keys("LINEAR", 4)]},
                {"name": "Smile", "channels": [track(1, "translation", 0), track(2, "weights", 1)], "samplers": [keys("STEP", 4), keys("LINEAR", 3)]},
            ],
        }),
    )
}

struct Stage {
    engine: Engine,
    dir: TempDir,
    puppet: Id,
}

impl Stage {
    fn new(more: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "puppet.glb", &puppet());
        fs::create_dir(dir.path().join("scripts")).unwrap();
        fs::write(
            dir.path().join("scripts/smile.ts"),
            "import { set, get, type Id } from \"locus\";
export function tick([me]: Id[]): void {
  if (get(me, \"Animation\")!.name === \"Slide\") set(me, \"Animation\", { name: \"Smile\", looped: false });
}
",
        )
        .unwrap();
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(dir.path().into()));
        let mut components = json!({"Name": "Puppet", "Model": "puppet.glb"});
        (components.as_object_mut().unwrap()).extend(more.as_object().unwrap().clone());
        let puppet = engine.spawn(components);
        Self {
            engine,
            dir,
            puppet,
        }
    }

    fn id(&mut self, name: &str) -> Id {
        let mut scene = self.engine.scene().into_iter();
        let found = scene.find(|entity| entity.name.as_deref() == Some(name));
        found.expect(name).id
    }

    /// The x of the arm, that of the hand and the weight of the shape.
    fn pose(&mut self) -> [f32; 3] {
        let [arm, hand] = ["Arm", "Hand"].map(|name| {
            let id = self.id(name);
            let place = &self.engine.get(id).components["Transform"]["translation"];
            place[0].as_f64().unwrap() as f32
        });
        let mut weights = self.engine.0.world_mut().query::<&MorphWeights>();
        let weights = weights.single(self.engine.0.world()).unwrap().weights();
        [arm, hand, weights[0]].map(|number| (number * 1000.0).round() / 1000.0)
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn set(&mut self, path: &str, value: Value) {
        self.engine.call(json!({"do": "set", "id": self.puppet, "component": "Animation", "path": path, "value": value}));
    }
}

const REST: [f32; 3] = [5.0, 0.0, 0.25];

#[test]
fn the_pose_follows_from_the_tick() {
    let rows = [
        // The first tick shows the beginning; ninety of them are the one and a half seconds.
        (json!({"name": "Slide"}), 1, [-1.0, 0.0, 0.25]),
        (json!({"name": "Slide"}), 46, [0.0, 0.0, 0.25]),
        (json!({"name": "Slide"}), 91, [-1.0, 0.0, 0.25]),
        (json!({"name": "Slide"}), 136, [0.0, 0.0, 0.25]),
        (
            json!({"name": "Slide", "looped": false}),
            200,
            [1.0, 0.0, 0.25],
        ),
        (json!({"name": "Slide", "speed": 2}), 24, [0.022, 0.0, 0.25]),
        (json!({"name": "Slide", "speed": 0}), 50, [-1.0, 0.0, 0.25]),
        (
            json!({"name": "Smile", "looped": false}),
            46,
            [5.0, -1.0, 0.75],
        ),
        (
            json!({"name": "Smile", "looped": false}),
            100,
            [5.0, 1.0, 1.5],
        ),
        (json!({"name": ""}), 10, REST),
    ];
    for (animation, ticks, pose) in rows {
        let mut stage = Stage::new(json!({"Animation": animation}));
        // Loads the look, which is not to matter.
        stage
            .engine
            .call(json!({"do": "cast", "from": [0, 50, 0], "direction": [0, -1, 0]}));
        let scene = stage.engine.scene();
        assert_eq!(stage.pose(), REST, "{animation} in Edit");
        for run in 0..2 {
            stage.engine.call(json!({"do": "pause"}));
            stage.step(ticks);
            assert_eq!(stage.pose(), pose, "{animation} after {ticks}, run {run}");
            for _ in 0..3 {
                stage.engine.0.update();
            }
            assert_eq!(stage.pose(), pose, "{animation} held");
            stage.engine.call(json!({"do": "stop"}));
            stage
                .engine
                .call(json!({"do": "cast", "from": [0, 50, 0], "direction": [0, -1, 0]}));
            assert_eq!(stage.engine.scene(), scene, "{animation} stopped");
            assert_eq!(stage.pose(), REST, "{animation} stopped");
        }
    }
}

#[test]
fn another_animation_starts_from_how_the_model_was() {
    let mut stage = Stage::new(json!({"Animation": {"name": "Slide"}}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(46);
    stage.set("speed", json!(3));
    stage.step(2);
    // On from where it was: one tick at the old speed is still under way.
    assert_eq!(stage.pose(), [0.089, 0.0, 0.25]);
    stage.set("name", json!("Smile"));
    stage.step(1);
    assert_eq!(stage.pose(), [5.0, -1.0, 0.0]);
    let puppet = stage.puppet;
    stage
        .engine
        .call(json!({"do": "remove", "id": puppet, "components": ["Animation"]}));
    stage.step(1);
    assert_eq!(stage.pose(), REST);
}

#[test]
fn a_script_plays_an_animation_and_a_solid_on_a_node_goes_along() {
    let mut stage =
        Stage::new(json!({"Animation": {"name": "Slide"}, "Script": {"file": "scripts/smile.ts"}}));
    stage.engine.call(json!({"do": "pause"}));
    let hand = stage.id("Hand");
    let above = |stage: &mut Stage, x: f32| {
        let cast = json!({"do": "cast", "from": [x, 50, 1], "direction": [0, -1, 0]});
        match stage.engine.call(cast) {
            Reply::Hit(hit) => hit.is_some_and(|hit| hit.id == hand),
            other => panic!("{other:?}"),
        }
    };
    stage.step(1);
    // The arm at -1, which the engine has at 1. The script comes after the pose.
    assert!(above(&mut stage, 1.5) && !above(&mut stage, -5.0));
    stage.step(1);
    // The arm back at 5, and the hand at -1 from there.
    assert_eq!(stage.pose(), [5.0, -1.0, 0.0]);
    assert!(above(&mut stage, -4.0) && !above(&mut stage, 1.5));
}

#[test]
fn what_can_not_be_played_is_refused_and_what_can_is_history() {
    let mut stage = Stage::new(json!({}));
    let (puppet, arm) = (stage.puppet, stage.id("Arm"));
    let play = |id: Id, animation: Value| json!({"do": "insert", "id": id, "components": {"Animation": animation}});
    let rows = [
        (
            play(puppet, json!({"name": "Run"})),
            r#"it has ["Slide", "Smile"]"#,
        ),
        (
            play(puppet, json!({"name": "Slide", "speed": -1})),
            "0 or more",
        ),
        (
            play(arm, json!({"name": "Slide"})),
            "on the entity with the Model",
        ),
        (
            json!({"do": "spawn", "components": {"Animation": {"name": "Slide"}}}),
            "on the entity with the Model",
        ),
    ];
    let scene = stage.engine.scene();
    for (command, reason) in rows {
        let error = stage.engine.refused(command.clone());
        assert!(
            matches!(&error, CommandError::BadValue(why) if why.contains(reason)),
            "{command}: {error}"
        );
        assert_eq!(stage.engine.scene(), scene, "{command}");
    }
    stage.engine.call(play(puppet, json!({"name": "Slide"})));
    let played = stage.engine.scene();
    let without = json!({"do": "remove", "id": puppet, "components": ["Model"]});
    assert!(
        stage
            .engine
            .refused(without)
            .to_string()
            .contains("take it off first")
    );
    stage.engine.call(json!({"do": "undo"}));
    assert_eq!(stage.engine.scene(), scene);
    stage.engine.call(json!({"do": "redo"}));
    assert_eq!(stage.engine.scene(), played);

    // An action that got another name in Blender costs nothing but itself.
    let path = stage.dir.path().join("world.bsn");
    stage.engine.call(json!({"do": "save", "path": path}));
    put(
        stage.dir.path(),
        "puppet.glb",
        &glb(json!([{"name": "Arm"}]), json!({})),
    );
    stage.engine.call(json!({"do": "open", "path": path}));
    assert_eq!(
        stage.engine.get(puppet).components["Animation"]["name"],
        "Slide"
    );
    stage.engine.call(json!({"do": "pause"}));
    stage.step(3);
}
