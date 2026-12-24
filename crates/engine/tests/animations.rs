//! Animations: which pose a model is in at which tick, what of it lasts, and what is refused.

mod common;
#[path = "common/model.rs"]
mod model;

use std::f32::consts::FRAC_1_SQRT_2;
use std::fs;

use bevy::mesh::morph::MorphWeights;
use bevy::prelude::{GlobalTransform, Name};
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Reply};
use model::{glb, pack, put};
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

/// A length in seconds, and of each track the node, the property and its values at the beginning and at the end.
type Action = (&'static str, f32, &'static [Move]);
type Move = (usize, &'static str, &'static [f32], &'static [f32]);

/// Hips that go forward, which is +Z in a glTF file, and turn left; a chest on them whose x says how much of the way is
/// over; and a hand on that.
const WALKER: [Action; 6] = [
    (
        "Idle",
        2.0,
        &[(0, "translation", &[0.0, 1.0, 0.0], &[0.0, 1.0, 0.0])],
    ),
    (
        "Walk",
        1.0,
        &[
            (0, "translation", &[0.0, 1.0, 0.0], &[0.0, 1.0, 2.0]),
            (1, "translation", &[0.0, 0.0, 0.0], &[1.0, 0.0, 0.0]),
        ],
    ),
    (
        "Run",
        0.5,
        &[
            (0, "translation", &[0.0, 1.0, 0.0], &[0.0, 1.0, 3.0]),
            (1, "translation", &[0.0, 0.0, 0.0], &[1.0, 0.0, 0.0]),
        ],
    ),
    (
        "Turn",
        1.0,
        &[(
            0,
            "rotation",
            &[0.0, 0.0, 0.0, 1.0],
            &[0.0, FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2],
        )],
    ),
    (
        "Strike",
        0.5,
        &[
            (0, "translation", &[9.0, 1.0, 0.0], &[9.0, 1.0, 0.0]),
            (2, "translation", &[0.0, 0.0, 0.0], &[0.0, 4.0, 0.0]),
        ],
    ),
    (
        "Fall",
        1.0,
        &[(0, "translation", &[0.0, 1.0, 0.0], &[0.0, 0.0, 0.0])],
    ),
];

fn walker() -> Vec<u8> {
    let (mut bin, mut accessors, mut views) = (Vec::new(), Vec::new(), Vec::new());
    let mut accessor = |values: &[f32], wide: usize| {
        let form = ["", "SCALAR", "", "VEC3", "VEC4"][wide];
        let size = values.len() * 4;
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": size}));
        accessors.push(json!({"bufferView": accessors.len(), "componentType": 5126, "count": values.len() / wide, "type": form, "min": &values[..wide], "max": &values[values.len() - wide..]}));
        bin.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        accessors.len() - 1
    };
    let animations: Vec<Value> = WALKER
        .iter()
        .map(|(name, seconds, moves)| {
            let input = accessor(&[0.0, *seconds], 1);
            let samplers: Vec<Value> = (moves.iter())
                .map(|(.., from, to)| json!({"input": input, "output": accessor(&[*from, *to].concat(), from.len())}))
                .collect();
            let channels: Vec<Value> = (moves.iter().enumerate())
                .map(|(sampler, (node, path, ..))| json!({"sampler": sampler, "target": {"node": node, "path": path}}))
                .collect();
            let events = json!({"locus": {"events": [{"name": "footstep", "seconds": 0.25}]}});
            json!({"name": name, "samplers": samplers, "channels": channels, "extras": events})
        })
        .collect();
    let gltf = json!({
        "asset": {"version": "2.0"},
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"name": "Hips", "translation": [0, 1, 0], "children": [1]},
            {"name": "Chest", "children": [2]},
            {"name": "Hand"},
        ],
        "skins": [{"joints": [0, 1, 2]}],
        "animations": animations,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    pack(&gltf, &bin)
}

struct Stage {
    engine: Engine,
    dir: TempDir,
    puppet: Id,
}

impl Stage {
    fn new(more: Value) -> Self {
        Self::of(&puppet(), more)
    }

    /// With this graph in "graph.json".
    fn graph(graph: &Value, parameters: Value) -> Self {
        let mut stage = Self::of(&walker(), json!({}));
        fs::write(stage.dir.path().join("graph.json"), graph.to_string()).unwrap();
        let plays = json!({"AnimationGraph": {"file": "graph.json", "parameters": parameters}});
        stage
            .engine
            .call(json!({"do": "insert", "id": stage.puppet, "components": plays}));
        stage
    }

    fn of(model: &[u8], more: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "puppet.glb", model);
        fs::create_dir(dir.path().join("scripts")).unwrap();
        fs::write(
            dir.path().join("scripts/smile.ts"),
            "import { set, get, type Id } from \"locus\";
export function tick([me]: Id[]): void {
  if (get(me, \"Animation\")!.name === \"Slide\") set(me, \"Animation\", { name: \"Smile\", looped: false, fade: 0 });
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

impl Stage {
    fn animate(&mut self, parameters: Value) {
        self.engine
            .call(json!({"do": "animate", "id": self.puppet, "parameters": parameters}));
    }

    fn component(&mut self, id: Id, name: &str) -> Value {
        self.engine.get(id).components[name].clone()
    }

    /// Of a node of the walker, in thousandths.
    fn place(&mut self, node: &str) -> [i32; 3] {
        let id = self.id(node);
        numbers(&self.component(id, "Transform")["translation"])
    }

    /// The states of a layer, the newest first, with the thousandths of the way that are over.
    fn playing(&mut self, layer: usize) -> Vec<(String, i32)> {
        let state = self.component(self.puppet, "AnimationState");
        let playing = state["layers"][layer]["playing"].as_array().unwrap().iter();
        let row = |of: &Value| {
            (
                of["state"].as_str().unwrap().to_owned(),
                thousandths(&of["over"]),
            )
        };
        playing.map(row).collect()
    }
}

fn thousandths(number: &Value) -> i32 {
    (number.as_f64().unwrap() * 1000.0).round() as i32
}

fn numbers<const N: usize>(list: &Value) -> [i32; N] {
    let list: Vec<i32> = list.as_array().unwrap().iter().map(thousandths).collect();
    list.try_into().unwrap()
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
fn a_pose_to_look_at_is_seen_and_changes_nothing() {
    let mut stage = Stage::new(json!({}));
    let puppet = stage.puppet;
    let look = json!({"do": "look", "from": {"eye": [0, 0, 9], "at": [0, 0, 0]}});
    stage.engine.call(look.clone());
    let (scene, status) = (stage.engine.scene(), stage.engine.status());
    let rows = [
        (json!({"animation": "Slide"}), -1.0, 0.25),
        (json!({"animation": "Slide", "seconds": 0.75}), 0.0, 0.25),
        (json!({"animation": "Slide", "seconds": 9}), 1.0, 0.25),
        (json!({"animation": "Smile", "seconds": 0.75}), 5.0, 0.75),
        (json!({}), 5.0, 0.25),
    ];
    let mut arms = (stage.engine.0.world_mut()).query::<(&Name, &GlobalTransform)>();
    let mut weights = stage.engine.0.world_mut().query::<&MorphWeights>();
    for (mut row, x, weight) in rows {
        (row["do"], row["id"]) = (json!("pose"), json!(puppet));
        stage.engine.call(row.clone());
        // It waits until every place is worked out.
        stage.engine.call(look.clone());
        stage.engine.0.update();
        let world = stage.engine.0.world();
        let arm = arms.iter(world).find(|(name, _)| name.as_str() == "Arm");
        // The engine looks the other way than glTF.
        let seen = -arm.unwrap().1.translation().x;
        assert!((seen - x).abs() < 1e-5, "{row}: {seen}");
        assert_eq!(weights.single(world).unwrap().weights()[0], weight, "{row}");
        assert_eq!(stage.engine.scene(), scene, "{row}");
        assert_eq!(stage.engine.status(), status, "{row}");
    }
    let pose = |animation: &str| json!({"do": "pose", "id": puppet, "animation": animation});
    let error = stage.engine.refused(pose("Jump")).to_string();
    assert!(error.contains(r#"there are ["Slide", "Smile"]"#), "{error}");
    // A game begins from the scene.
    stage.engine.call(pose("Slide"));
    stage.engine.call(json!({"do": "pause"}));
    assert_eq!(stage.pose(), REST);
    stage.engine.call(json!({"do": "stop"}));
    stage.engine.0.update();
    assert_eq!(stage.pose(), REST);
}

#[test]
fn another_animation_starts_from_how_the_model_was() {
    let mut stage = Stage::new(json!({"Animation": {"name": "Slide", "fade": 0}}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(46);
    stage.set("speed", json!(3));
    stage.step(2);
    // On from where it was.
    assert_eq!(stage.pose(), [0.133, 0.0, 0.25]);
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
            r#"there are ["Slide", "Smile"]"#,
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

#[test]
fn a_new_name_comes_in_over_the_old_one() {
    let mut stage = Stage::new(json!({"Animation": {"name": "Slide", "speed": 0, "fade": 0.5}}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(1);
    assert_eq!(
        stage.pose()[0],
        -1.0,
        "the first has nothing to come in over"
    );
    // Back to how it was made, at 5. A fade that is cut short goes on from where it is.
    stage.set("name", json!(""));
    let rows = [
        (1, -1.0),
        (1, -0.98),
        (14, 2.0),
        (14, 4.98),
        (1, 5.0),
        (5, 5.0),
    ];
    for (ticks, arm) in rows {
        stage.step(ticks);
        assert_eq!(stage.pose()[0], arm);
    }
    stage.set("name", json!("Slide"));
    stage.step(16);
    assert_eq!(stage.pose()[0], 2.0);
    stage.set("name", json!("Smile"));
    stage.step(1);
    assert_eq!(stage.pose()[0], 1.7, "one more tick of the fade");
}

fn moves() -> Value {
    json!({
        "parameters": {"speed": 0, "strike": 0},
        "once": ["strike"],
        "layers": [
            {
                "name": "body",
                "states": [
                    {"name": "Stand", "actions": [{"action": "Idle"}]},
                    {"name": "Move", "along": ["speed"], "actions": [
                        {"action": "Idle", "at": [0]}, {"action": "Walk", "at": [2]}, {"action": "Run", "at": [6]},
                    ]},
                    {"name": "Sprint", "actions": [{"action": "Run"}]},
                ],
                "transitions": [
                    {"from": "Stand", "to": "Move", "when": {"speed": {"above": 0.5}}, "fade": 0.5},
                    {"from": "Move", "to": "Sprint", "when": {"speed": {"above": 7}}, "fade": 0.5, "in_step": true},
                    {"to": "Stand", "when": {"speed": {"below": 0.5}}, "fade": 0},
                ],
            },
            {
                "name": "arms",
                "bones": ["Chest"],
                "states": [
                    {"name": "None"},
                    {"name": "Strike", "actions": [{"action": "Strike"}], "looped": false},
                ],
                "transitions": [
                    {"to": "Strike", "when": {"strike": {"above": 0}}, "fade": 0},
                    {"from": "Strike", "to": "None", "after": 1, "fade": 0},
                ],
            },
        ],
    })
}

#[test]
fn actions_are_mixed_by_where_the_parameters_are() {
    // The speed, the ticks, how much of the way is over then, and the x of the chest.
    let rows = [
        (2, 31, 500, 500),
        // Half of each: three quarters of a second long.
        (4, 31, 667, 667),
        // The idle one has no track for the chest, and is two seconds long.
        (1, 46, 500, 250),
        (9, 16, 500, 500),
    ];
    for (speed, ticks, over, chest) in rows {
        let mut graph = moves();
        graph["layers"][0]["states"]
            .as_array_mut()
            .unwrap()
            .swap(0, 1);
        graph["layers"][0]["transitions"] = json!([]);
        let mut stage = Stage::graph(&graph, json!({"speed": speed}));
        stage.engine.call(json!({"do": "pause"}));
        stage.step(ticks);
        assert_eq!(stage.playing(0), [("Move".into(), over)], "{speed}");
        assert_eq!(stage.place("Chest")[0], chest, "{speed}");
    }
    // Along two numbers: in the middle of four there is as much of each.
    let mut graph = moves();
    let corner = |action: &str, at: [i32; 2]| json!({"action": action, "at": at});
    graph["layers"] = json!([{"states": [{"name": "Any", "along": ["speed", "strike"], "actions": [
        corner("Walk", [-1, -1]), corner("Fall", [1, -1]), corner("Idle", [-1, 1]), corner("Strike", [1, 1]),
    ]}]}]);
    let mut stage = Stage::graph(&graph, json!({}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(1);
    assert_eq!(stage.place("Hips"), [2250, 1000, 0]);
}

#[test]
fn a_graph_goes_from_state_to_state() {
    let mut stage = Stage::graph(&moves(), json!({}));
    stage.engine.call(json!({"do": "pause"}));
    let row = |state: &str, over: i32| (state.to_owned(), over);
    stage.step(31);
    assert_eq!(stage.playing(0), [row("Stand", 250)]);
    stage.animate(json!({"speed": 2}));
    stage.step(16);
    assert_eq!(stage.playing(0), [row("Move", 250), row("Stand", 383)]);
    assert_eq!(stage.place("Chest")[0], 125, "half of it has come in");
    stage.step(15);
    assert_eq!(stage.playing(0), [row("Move", 500)]);

    // In step both are at the same part, at a pace that goes over from one to the other.
    stage.animate(json!({"speed": 8}));
    stage.step(1);
    let begun = stage.playing(0);
    assert_eq!(begun[0].1, begun[1].1);
    stage.step(15);
    let half = stage.playing(0);
    assert_eq!(half[0].1, half[1].1);
    stage.step(15);
    assert_eq!(stage.playing(0).len(), 1);

    // The arms strike once and then leave the bones to the body; the hips are not theirs.
    stage.animate(json!({"speed": 0, "strike": 1}));
    stage.step(16);
    assert_eq!(stage.playing(1), [row("Strike", 500)]);
    assert_eq!(stage.place("Hand"), [0, 2000, 0]);
    assert_eq!(stage.place("Hips"), [0, 1000, 0]);
    let given = stage.component(stage.puppet, "AnimationGraph")["parameters"].clone();
    assert_eq!(given, json!({"speed": 0.0}), "a strike is for one tick");
    stage.step(16);
    assert_eq!(stage.playing(1), [row("None", 17)]);
    assert_eq!(stage.place("Hand"), [0, 0, 0]);

    // All that it goes by is in the scene: the same from the beginning gives the same.
    let puppet = stage.puppet;
    let mut run = || {
        stage.engine.call(json!({"do": "stop"}));
        stage.engine.call(json!({"do": "pause"}));
        stage.animate(json!({"speed": 3, "strike": 1}));
        stage.step(77);
        (stage.engine.scene(), stage.engine.get(puppet))
    };
    assert_eq!(run(), run());
}

#[test]
fn the_graph_of_the_guide_plays() {
    let guide = include_str!("../../project/template/agents.md");
    let mut blocks = guide.split("```json\n").skip(1);
    let graph = blocks.find(|block| block.contains("\"layers\"")).unwrap();
    let graph = graph.split("```").next().unwrap();
    let mut stage = Stage::graph(&serde_json::from_str(graph).unwrap(), json!({}));
    stage.engine.call(json!({"do": "pause"}));
    stage.animate(json!({"speed": 6, "strike": 1}));
    stage.step(1);
    let begun = [0, 1].map(|layer| stage.playing(layer)[0].0.clone());
    assert_eq!(begun, ["Move", "Free"]);
    stage.animate(json!({"strike": 1}));
    stage.step(1);
    let next = [0, 1].map(|layer| stage.playing(layer)[0].0.clone());
    assert_eq!(next, ["Sprint", "Strike"]);
}

#[test]
fn a_graph_that_makes_no_sense_is_refused() {
    let state = |state: Value| {
        let mut graph = moves();
        graph["layers"][0]["states"][1] = state;
        graph
    };
    let transition = |transition: Value| {
        let mut graph = moves();
        graph["layers"][0]["transitions"][0] = transition;
        graph
    };
    let mut boneless = moves();
    boneless["layers"][1]["bones"] = json!(["Tail"]);
    let mut measured = moves();
    measured["character"] = json!({"pace": "Speed"});
    let rows = [
        (measured, r#"no parameter "pace"; there are"#),
        (
            state(json!({"name": "Move", "actions": [{"action": "Hop"}]})),
            r#"no animation "Hop"; there are ["Idle""#,
        ),
        (
            state(json!({"name": "Move", "along": ["pace"]})),
            r#"no parameter "pace"; there are ["speed", "strike"]"#,
        ),
        (
            state(json!({"name": "Move", "along": ["speed"], "actions": [{"action": "Walk"}]})),
            "a number for each parameter",
        ),
        (
            state(json!({"name": "Move", "actions": [{"action": "Walk"}, {"action": "Run"}]})),
            "at the same place",
        ),
        (state(json!({"name": "Stand"})), "a name of its own"),
        (
            state(json!({"name": "Move", "loop": true})),
            "unknown field",
        ),
        (
            transition(json!({"to": "Jump"})),
            r#"no state "Jump"; there are ["Stand""#,
        ),
        (
            transition(json!({"to": "Move", "when": {"pace": {}}})),
            "no parameter",
        ),
        (
            transition(json!({"from": "Stand", "to": "Move", "after": 1})),
            "\"looped\": false",
        ),
        (boneless, r#"no bone "Tail"; it has ["Chest", "Hand""#),
        (json!({}), "no layers"),
    ];
    let mut stage = Stage::of(&walker(), json!({}));
    let puppet = stage.puppet;
    let plays = json!({"do": "insert", "id": puppet, "components": {"AnimationGraph": {"file": "graph.json"}}});
    let file = stage.dir.path().join("graph.json");
    for (graph, reason) in rows {
        fs::write(&file, graph.to_string()).unwrap();
        let error = stage.engine.refused(plays.clone()).to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    fs::write(&file, moves().to_string()).unwrap();
    stage.engine.call(plays);
    let mut wrong = |text: String| {
        fs::write(&file, text).unwrap();
        let Reply::Graphs(graphs) = stage.engine.call(json!({"do": "graphs"})) else {
            panic!("a list of graphs");
        };
        assert_eq!(graphs.len(), 1);
        assert_eq!(
            (graphs[0].file.as_str(), &graphs[0].entities[..]),
            ("graph.json", &[puppet][..])
        );
        (graphs[0].error.clone()).map(|error| (error.line, error.column, error.text))
    };
    let lines = |state: &str| {
        format!("{{\"layers\": [\n  {{\"name\": \"a\", \"states\": [\n    {state}\n  ]}}\n]}}")
    };
    let rows = [
        (
            lines(r#"{"name": "Go", "lop": true}"#),
            3,
            24,
            "unknown field",
        ),
        (lines(r#"{"name": "Go", "speed": -1}"#), 3, 14, "0 or more"),
        (
            lines(r#"{"name": "Go", "actions": [{"action": "Hop"}]}"#),
            3,
            43,
            "no animation \"Hop\"",
        ),
    ];
    for (text, line, column, reason) in rows {
        let (at, across, said) = wrong(text).expect(reason);
        assert_eq!((at, across), (Some(line), Some(column)), "{said}");
        assert!(said.contains(reason), "{said}");
    }
    assert_eq!(wrong(moves().to_string()), None);
    let animate =
        |parameters: Value| json!({"do": "animate", "id": puppet, "parameters": parameters});
    let error = stage
        .engine
        .refused(animate(json!({"sped": 1})))
        .to_string();
    assert!(
        error.contains(r#"there are ["speed", "strike"]"#),
        "{error}"
    );
    let before = stage.engine.scene();
    stage.engine.call(animate(json!({"speed": 1})));
    let (animated, path) = (stage.engine.scene(), stage.dir.path().join("main.bsn"));
    stage.engine.call(json!({"do": "save", "path": path}));
    stage.engine.call(json!({"do": "undo"}));
    assert_eq!(stage.engine.scene(), before);
    stage.engine.call(json!({"do": "open", "path": path}));
    assert_eq!(stage.engine.scene(), animated);
    let both = json!({"do": "insert", "id": puppet, "components": {"Animation": {"name": "Walk"}}});
    assert!(stage.engine.refused(both).to_string().contains("not both"));

    // A version that is broken in the middle of a game does nothing to it.
    stage.engine.call(json!({"do": "pause"}));
    fs::write(&file, "{").unwrap();
    stage.step(3);
    assert_eq!(stage.playing(0)[0].0, "Move");
}

#[test]
fn root_motion_moves_the_entity() {
    let half = f64::from(FRAC_1_SQRT_2);
    let body = json!({"RigidBody": "Kinematic", "Solid": {"Of": {"Cuboid": {"size": [1, 1, 1]}}}});
    let to_the_left = json!({"rotation": [0, half, 0, half]});
    // The action, what else there is, the ticks; then where the entity is, how it is turned, and where the hips are in it.
    let rows = [
        ("Walk", "Mesh", json!({}), 31, [0, 0, 0], 0, [0, 1000, 1000]),
        (
            "Walk",
            "Entity",
            json!({}),
            31,
            [0, 0, -1000],
            0,
            [0, 1000, 0],
        ),
        // Round and round.
        (
            "Walk",
            "Entity",
            json!({}),
            151,
            [0, 0, -5000],
            0,
            [0, 1000, 0],
        ),
        ("Walk", "Entity", body, 151, [0, 0, -5000], 0, [0, 1000, 0]),
        (
            "Walk",
            "Entity",
            json!({"Transform": to_the_left}),
            31,
            [-1000, 0, 0],
            90,
            [0, 1000, 0],
        ),
        ("Walk", "Told", json!({}), 31, [0, 0, 0], 0, [0, 1000, 0]),
        (
            "Turn",
            "Entity",
            json!({}),
            121,
            [0, 0, 0],
            180,
            [0, 1000, 0],
        ),
        // Up and down is not over the ground.
        ("Fall", "Entity", json!({}), 31, [0, 0, 0], 0, [0, 500, 0]),
    ];
    for (action, root_motion, more, ticks, place, turned, hips) in rows {
        let mut components =
            json!({"Animation": {"name": action, "root_motion": root_motion, "fade": 0.5}});
        components
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let what = format!("{components} after {ticks}");
        let mut stage = Stage::of(&walker(), components);
        stage.engine.call(json!({"do": "pause"}));
        stage.step(ticks);
        let near = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2);
        let now = stage.component(stage.puppet, "Transform");
        assert!(near(numbers(&now["translation"]), place), "{what}: {now}");
        let rotation = &now["rotation"];
        let angle = 2.0
            * rotation[1]
                .as_f64()
                .unwrap()
                .atan2(rotation[3].as_f64().unwrap());
        let off = (angle.to_degrees() - f64::from(turned)).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 0.1, "{what}: {now}");
        let there = stage.place("Hips");
        assert!(near(there, hips), "{what}: {there:?}");

        let state = stage.component(stage.puppet, "AnimationState");
        let speed = numbers::<3>(&state["velocity"]).map(|part| i64::from(part).pow(2));
        let speed = (speed.iter().sum::<i64>() as f64).sqrt();
        let expected = f64::from(u8::from(action == "Walk" && root_motion != "Mesh")) * 2000.0;
        assert!((speed - expected).abs() < 2.0, "{what}: {state}");
        // It comes to rest with the fade.
        stage.set("name", json!("Idle"));
        stage.step(31);
        let rests = stage.component(stage.puppet, "Transform");
        stage.step(10);
        assert_eq!(stage.component(stage.puppet, "Transform"), rests, "{what}");
    }
}

/// A character with the walker as its child, whose graph goes by what the character does.
fn hero(states: Value, transitions: Value) -> (Stage, Id) {
    let graph = json!({
        "parameters": {"pace": 0, "air": 0, "strike": 0},
        "once": ["strike"],
        "character": {"pace": "Speed", "air": "Airborne"},
        "layers": [{"states": states, "transitions": transitions}],
    });
    let mut stage = Stage::graph(&graph, json!({}));
    stage.engine.spawn(
        json!({"Shape": {"Plane": {"size": [60, 60]}}, "Solid": "AsSeen", "RigidBody": "Static"}),
    );
    let wall = json!({"Shape": {"Cuboid": {"size": [20, 4, 1]}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": [0, 2, -8.5]}});
    stage.engine.spawn(wall);
    let hero = stage.engine.spawn(json!({"Character": {"speed": 4}, "Shape": {"Capsule": {"radius": 0.4, "length": 1}}, "Transform": {"translation": [0, 0.91, 0]}}));
    let model = stage.puppet;
    stage
        .engine
        .call(json!({"do": "reparent", "id": model, "parent": hero}));
    stage.engine.call(json!({"do": "set", "id": model, "component": "Transform", "path": "translation.y", "value": -0.91}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(2);
    (stage, hero)
}

#[test]
fn a_graph_follows_the_character_that_the_model_is_below() {
    let (mut stage, hero) = hero(
        json!([
            {"name": "Move", "along": ["pace"], "actions": [
                {"action": "Idle", "at": [0]}, {"action": "Walk", "at": [2]}, {"action": "Run", "at": [6]},
            ]},
            {"name": "Air", "actions": [{"action": "Fall"}], "looped": false},
            {"name": "Land", "actions": [{"action": "Strike"}], "looped": false},
        ]),
        json!([
            {"to": "Air", "when": {"air": {"above": 0}}},
            {"from": "Air", "to": "Land", "when": {"air": {"below": 1}}},
            {"from": "Land", "to": "Move", "after": 1},
        ]),
    );
    let steer = |stage: &mut Stage, steer: Value| {
        stage
            .engine
            .call(json!({"do": "insert", "id": hero, "components": {"Steer": steer}}));
    };
    let state = |stage: &mut Stage| stage.playing(0)[0].0.clone();
    // Half walk and half run, three quarters of a second a round: 30 ticks are two thirds of it.
    steer(&mut stage, json!({"go": [0, 1]}));
    stage.step(30);
    let before = stage.playing(0)[0].1;
    stage.step(30);
    assert_eq!((stage.playing(0)[0].1 - before).rem_euclid(1000), 667);
    // Against the wall it stands, whatever is asked of it.
    stage.step(120);
    assert_eq!(
        numbers::<3>(&stage.component(hero, "Stance")["velocity"]),
        [0; 3]
    );
    let before = stage.playing(0)[0].1;
    stage.step(30);
    assert_eq!(
        (stage.playing(0)[0].1 - before).rem_euclid(1000),
        250,
        "a quarter of the idle one"
    );

    steer(&mut stage, json!({"jump": true}));
    let mut seen = vec![state(&mut stage)];
    for _ in 0..120 {
        stage.step(1);
        let now = state(&mut stage);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    assert_eq!(seen, ["Move", "Air", "Land", "Move"]);
}

#[test]
fn root_motion_walks_a_character() {
    let (mut stage, hero) = hero(
        json!([
            {"name": "Stand", "actions": [{"action": "Idle"}]},
            {"name": "Lunge", "actions": [{"action": "Walk"}], "root_motion": "Entity"},
            {"name": "Spin", "actions": [{"action": "Turn"}], "root_motion": "Entity"},
        ]),
        json!([
            {"to": "Lunge", "when": {"strike": {"above": 0, "below": 2}}, "fade": 0},
            {"to": "Spin", "when": {"strike": {"above": 2}}, "fade": 0},
        ]),
    );
    let place =
        |stage: &mut Stage| numbers::<3>(&stage.component(hero, "Transform")["translation"]);
    let near =
        |now: [i32; 3], then: [i32; 3]| now.iter().zip(then).all(|(a, b)| (a - b).abs() <= 3);
    // The 2 m a second of the action, and not the 4 of the character; what is asked of it does not count.
    stage.animate(json!({"strike": 1}));
    stage.step(1);
    let begun = place(&mut stage);
    stage
        .engine
        .call(json!({"do": "insert", "id": hero, "components": {"Steer": {"go": [1, 0]}}}));
    stage.step(60);
    let now = place(&mut stage);
    assert!(
        near(now, [begun[0], 910, begun[2] - 2000]),
        "{begun:?} {now:?}"
    );
    assert_eq!(stage.place("Hips"), [0, 1000, 0]);
    // A wall stops it as it does any character.
    stage.step(240);
    let now = place(&mut stage);
    assert!(near(now, [begun[0], 910, -7590]), "{now:?}");
    // It turns the character too, which then goes on where that looks.
    stage.animate(json!({"strike": 3}));
    stage.step(61);
    let turned = &stage.component(hero, "Transform")["rotation"];
    let angle = 2.0
        * turned[1]
            .as_f64()
            .unwrap()
            .atan2(turned[3].as_f64().unwrap());
    assert!((angle.to_degrees() - 90.0).abs() < 0.2, "{turned}");
}

#[test]
fn what_happens_in_an_action_is_a_signal() {
    let mut stage = Stage::of(&walker(), json!({}));
    let hears = "import { get, set, type Id } from \"locus\";
export function tick(): void {}
export function step(self: Id, data: { action: string }): void {
  const [x, y, z] = get(self, \"Transform\")!.translation;
  set(self, \"Transform\", { translation: [x + 1, y, z] });
  set(self, \"Name\", data.action);
}
";
    fs::write(stage.dir.path().join("scripts/step.ts"), hears).unwrap();
    let ear = stage
        .engine
        .spawn(json!({"Name": "Ear", "Script": {"file": "scripts/step.ts"}}));
    let connections = json!([{"signal": "footstep", "target": ear, "function": "step"}]);
    let plays = json!({"Animation": {"name": "Walk"}, "Connections": connections});
    stage
        .engine
        .call(json!({"do": "insert", "id": stage.puppet, "components": plays}));
    stage.engine.call(json!({"do": "pause"}));
    // A quarter of the way, once a second.
    for (ticks, steps) in [(15, 0), (2, 1), (58, 1), (2, 2), (120, 4)] {
        stage.step(ticks);
        assert_eq!(
            numbers::<3>(&stage.component(ear, "Transform")["translation"])[0],
            steps * 1000
        );
    }
    assert_eq!(stage.component(ear, "Name"), "Walk");
}

#[test]
fn a_script_sets_parameters_and_reads_the_state() {
    let mut stage = Stage::graph(&moves(), json!({}));
    let source = "import { animate, get, set, type Id } from \"locus\";
export function tick([me]: Id[]): void {
  const state = get(me, \"AnimationState\")?.layers[0].playing[0].state;
  animate(me, { speed: 2, strike: true });
  let error = \"\";
  try { animate(me, { sped: 1 }); } catch (thrown) { error = String(thrown); }
  try { set(me, \"Animation\", { name: \"Hop\" }); } catch (thrown) { error += String(thrown); }
  set(me, \"Name\", `${state} ${error}`);
}
";
    fs::write(stage.dir.path().join("scripts/run.ts"), source).unwrap();
    let script = json!({"Script": {"file": "scripts/run.ts"}});
    stage
        .engine
        .call(json!({"do": "insert", "id": stage.puppet, "components": script}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(2);
    let name = stage.component(stage.puppet, "Name");
    let name = name.as_str().unwrap();
    assert!(name.starts_with("Move Error"), "{name}");
    assert!(name.contains(r#"there are ["speed", "strike"]"#), "{name}");
    assert_eq!(stage.playing(1)[0].0, "Strike");
}
