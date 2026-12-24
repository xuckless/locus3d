//! Staging: models posed by hand and from files, pieces of a kit put together, and cameras placed and cut between.

mod common;
#[path = "common/model.rs"]
mod model;

use bevy::input::ButtonState;
use bevy::prelude::{GlobalTransform, Name};
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Framed, Id, Reply, Seen};
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

struct Stage {
    engine: Engine,
    dir: TempDir,
}

/// Hips with two arms of a metre, each a little bent back, the upper arm in two pieces as rigs have them. Hop moves the
/// hips. The model looks along +Z in its file, and so along -Z in a scene, with its left at -X.
fn puppet() -> Vec<u8> {
    let arm = |side: &str, first: u64, out: f32| {
        [
            json!({"name": format!("DEF-Upper1.{side}"), "translation": [0.2 * out, 0.5, 0], "children": [first + 1]}),
            json!({"name": format!("DEF-Upper2.{side}"), "translation": [0.25 * out, 0, -0.01], "children": [first + 2]}),
            json!({"name": format!("DEF-Fore.{side}"), "translation": [0.25 * out, 0, -0.01], "children": [first + 3]}),
            json!({"name": format!("DEF-Hand.{side}"), "mesh": 0, "scale": [0.1, 0.1, 0.1], "translation": [0.5 * out, 0, 0.02]}),
        ]
    };
    let mut nodes = vec![json!({"name": "Hips", "translation": [0, 1, 0], "children": [1, 5]})];
    nodes.extend(arm("L", 1, 1.0));
    nodes.extend(arm("R", 5, -1.0));
    let channel = json!({"target": {"node": 0, "path": "translation"}, "sampler": 0});
    let sampler = json!({"input": 3, "output": 4, "interpolation": "STEP"});
    let hop = json!({"name": "Hop", "channels": [channel], "samplers": [sampler]});
    glb(nodes.into(), json!({"animations": [hop]}))
}

/// A command with more fields.
fn with(mut command: Value, more: Value) -> Value {
    let fields = command.as_object_mut().unwrap();
    fields.extend(more.as_object().unwrap().clone());
    command
}

impl Stage {
    fn new(engine: Engine) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut stage = Self { engine, dir };
        (stage.engine.0).insert_resource(Project(stage.dir.path().into()));
        stage.engine.call(json!({"do": "new_scene"}));
        stage
    }

    fn puppet(engine: Engine) -> (Self, Id) {
        let mut stage = Self::new(engine);
        put(stage.dir.path(), "puppet.glb", &puppet());
        let puppet = stage.engine.spawn(json!({"Model": "puppet.glb"}));
        (stage, puppet)
    }

    fn id(&mut self, name: &str) -> Id {
        let mut scene = self.engine.scene().into_iter();
        let found = scene.find(|entity| entity.name.as_deref() == Some(name));
        found.expect(name).id
    }

    /// Where an entity is in the world, in hundredths.
    fn at(&mut self, name: &str) -> [i32; 3] {
        let mut found = (self.engine.0.world_mut()).query::<(&Name, &GlobalTransform)>();
        let mut found = found.iter(self.engine.0.world());
        let (_, place) = found.find(|(known, _)| known.as_str() == name).expect(name);
        let at = place.translation() * 100.0;
        at.to_array().map(|number| number.round() as i32)
    }

    fn undo(&mut self) {
        self.engine.call(json!({"do": "undo"}));
    }

    fn refuses(&mut self, bad: &[(Value, &str)]) {
        for (command, expected) in bad {
            let error = self.engine.refused(command.clone()).to_string();
            assert!(error.contains(expected), "{command}: {error}");
        }
    }

    fn reach(&mut self, id: Id, to: [f32; 3]) -> f32 {
        match (self.engine).call(json!({"do": "reach", "id": id, "to": to})) {
            Reply::Reached(left) => left,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_hand_reaches_and_a_pose_is_kept_mirrored_and_taken_in_part() {
    let (mut stage, puppet) = Stage::puppet(Engine::new());
    let [hand, other, twist, upper, hips] = [
        "DEF-Hand.L",
        "DEF-Hand.R",
        "DEF-Upper2.L",
        "DEF-Upper1.R",
        "Hips",
    ]
    .map(|name| stage.id(name));
    let (was, went) = ([-120, 150, 0], [-60, 190, -30]);
    assert_eq!(stage.at("DEF-Hand.L"), was);
    assert!(stage.reach(hand, [-0.6, 1.9, -0.3]) < 0.001);
    assert_eq!(stage.at("DEF-Hand.L"), went);
    // The whole upper arm turned, not its second piece.
    assert_eq!(stage.engine.get(twist).changed, Vec::<String>::new());

    let save = |id: Id, file: &str| json!({"do": "save_pose", "id": id, "file": file});
    stage.engine.call(save(puppet, "poses/up.pose.json"));
    stage.undo();
    assert_eq!(stage.at("DEF-Hand.L"), was);

    let up = json!({"file": "poses/up.pose.json"});
    let rest = json!("rest");
    let take = |id: Id, from: &Value| json!({"do": "use_pose", "id": id, "from": from});
    let mirrored = json!({"mirrored": true});
    let flip = |[x, y, z]: [i32; 3]| [-x, y, z];
    // One after the other: where the left hand is then, and the right one.
    let rows = [
        (take(puppet, &up), went, flip(was)),
        (with(take(puppet, &up), mirrored.clone()), was, flip(went)),
        (take(puppet, &rest), was, flip(was)),
        (with(take(upper, &up), mirrored), was, flip(went)),
        (take(puppet, &up), went, flip(was)),
        (
            with(take(puppet, &rest), json!({"amount": 0})),
            went,
            flip(was),
        ),
        (take(upper, &rest), went, flip(was)),
    ];
    for (command, left, right) in rows {
        stage.engine.call(command.clone());
        let hands = ["DEF-Hand.L", "DEF-Hand.R"].map(|name| stage.at(name));
        assert_eq!(hands, [left, right], "{command}");
    }
    // Half of the way is neither.
    stage.engine.call(take(puppet, &rest));
    let half = with(take(puppet, &up), json!({"amount": 0.5}));
    stage.engine.call(half);
    let half = stage.at("DEF-Hand.L");
    assert!(half[1] > was[1] + 5 && half != went, "{half:?}");

    let hop = json!({"animation": {"name": "Hop", "seconds": 9}});
    stage.engine.call(take(puppet, &hop));
    assert_ne!(stage.at("Hips"), [0, 100, 0]);
    assert!(stage.reach(other, [50.0, 1.0, 0.0]) > 40.0);

    let scene = stage.engine.scene();
    let nowhere = json!({"to": [0, 0, 0]});
    stage.refuses(&[
        (
            with(json!({"do": "reach", "id": hips}), nowhere.clone()),
            "two others above",
        ),
        (
            with(json!({"do": "reach", "id": puppet}), nowhere),
            "two others above",
        ),
        (
            take(puppet, &json!({"file": "poses/none.pose.json"})),
            "none.pose.json",
        ),
        (
            take(puppet, &json!({"file": "../up.pose.json"})),
            "inside the project",
        ),
        (take(puppet, &json!({"animation": {"name": "Hep"}})), "Hop"),
        (with(take(puppet, &up), json!({"amount": 2})), "from 0 to 1"),
        (save(puppet, "poses/up.json"), ".pose.json"),
    ]);
    assert_eq!(stage.engine.scene(), scene);
}

#[test]
fn a_joint_is_pulled_in_the_view_and_that_is_one_step() {
    let (mut stage, puppet) = Stage::puppet(Engine::with_view());
    let hand = stage.id("DEF-Hand.R");
    stage.engine.call(json!({"do": "use_tool", "tool": "pose"}));
    stage.engine.call(json!({"do": "select", "ids": [puppet]}));
    let was = stage.at("DEF-Hand.R");
    let eye = stage.engine.eye();
    let ahead = eye.translation + *eye.forward();
    let from = json!({"eye": eye.translation.to_array(), "at": ahead.to_array()});
    let seen = stage.seen(json!({"from": from}));
    let [left, top, right, bottom] = seen.iter().find(|seen| seen.id == hand).unwrap().rect;
    let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
    stage.engine.point(x, y);
    stage.engine.button(ButtonState::Pressed);
    assert_eq!(stage.engine.status().selected, [hand]);
    for step in 1..=10 {
        let step = step as f32;
        stage.engine.point(x - 4.0 * step, y - 6.0 * step);
    }
    stage.engine.button(ButtonState::Released);
    let now = stage.at("DEF-Hand.R");
    assert!(now[0] < was[0] - 10 && now[1] > was[1] + 20, "{now:?}");
    assert_eq!(stage.engine.eye(), eye, "it is no orbit");
    stage.undo();
    assert_eq!(stage.at("DEF-Hand.R"), was);
}

impl Stage {
    /// A wall 2 wide and 1 high that stands on its place, with a socket on each side.
    fn wall(&mut self, name: &str, at: [f32; 3]) -> Id {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let place = json!({"translation": at});
        let wall = self.engine.spawn(json!({"Name": name, "Transform": place}));
        let socket = |side: &str, x: f32, turn: f32| {
            let place = json!({"translation": [x, 0, 0], "rotation": [0, turn, 0, half]});
            json!({"Name": format!("{name} {side}"), "Socket": {"kind": "wall"}, "Transform": place})
        };
        let form = json!({"Cuboid": {"size": [2, 1, 0.2]}});
        let parts = [
            json!({"Shape": form, "Transform": {"translation": [0, 0.5, 0]}}),
            socket("right", 1.0, half),
            socket("left", -1.0, -half),
        ];
        for part in parts {
            (self.engine).call(json!({"do": "spawn", "parent": wall, "components": part}));
        }
        wall
    }
}

#[test]
fn pieces_meet_at_their_sockets() {
    let mut stage = Stage::new(Engine::new());
    let one = stage.wall("One", [0.0; 3]);
    let two = stage.wall("Two", [5.0, 1.0, 3.0]);
    let join = |id: Id, to: Id| json!({"do": "join", "id": id, "to": to});
    stage.engine.call(join(two, one));
    assert_eq!(stage.at("Two"), [200, 0, 0]);
    assert_eq!(stage.at("Two right"), [300, 0, 0]);
    stage.undo();
    assert_eq!(stage.at("Two"), [500, 100, 300]);
    // By its other side it stands the other way around.
    let [right, first] = ["Two right", "One right"].map(|name| stage.id(name));
    stage.engine.call(join(right, first));
    assert_eq!(stage.at("Two"), [200, 0, 0]);
    assert_eq!(stage.at("Two left"), [300, 0, 0]);
    // Where one is taken, it is the free one.
    let three = stage.wall("Three", [2.1, 0.0, 0.0]);
    stage.engine.call(join(three, one));
    assert_eq!(stage.at("Three"), [-200, 0, 0]);

    let four = stage.wall("Four", [9.0; 3]);
    let door = (stage.engine).spawn(json!({"Socket": {"kind": "door"}}));
    stage.refuses(&[
        (join(four, door), r#""wall""#),
        (join(right, two), "of the same piece"),
        (join(four, Id(99)), "no entity 99"),
    ]);
}

#[test]
fn a_piece_that_is_dragged_near_another_jumps_to_it() {
    let mut stage = Stage::new(Engine::with_view());
    // The view's middle is on the piece, and the gap to the other is half a metre.
    let two = stage.wall("Two", [0.0; 3]);
    stage.wall("One", [-2.5, 0.0, 0.0]);
    stage.engine.call(json!({"do": "use_tool", "tool": "move"}));
    stage.engine.call(json!({"do": "select", "ids": [two]}));
    stage.engine.0.update();
    let drag = |stage: &mut Stage, by: f32| {
        stage.engine.point(690.0, 360.0);
        stage.engine.0.update();
        stage.engine.button(ButtonState::Pressed);
        for part in 1..=4 {
            stage.engine.point(690.0 + by * part as f32 / 4.0, 360.0);
        }
        stage.engine.0.update();
        stage.engine.button(ButtonState::Released);
        stage.engine.0.update();
        stage.at("Two")[0]
    };
    assert_eq!(drag(&mut stage, -30.0), -50, "it has jumped");
    stage.undo();
    assert_eq!(stage.at("Two"), [0; 3]);
    let away = drag(&mut stage, 30.0);
    assert!((10..100).contains(&away), "too far off to jump: {away}");
    stage.undo();
    stage
        .engine
        .call(json!({"do": "use_steps", "steps": {"sockets": false}}));
    let near = drag(&mut stage, -30.0);
    assert!((-49..-10).contains(&near), "{near}");
}

#[test]
fn things_are_put_down_together_and_packed_into_a_file() {
    let mut stage = Stage::new(Engine::new());
    let cube = |name: &str, at: [f32; 3]| json!({"Name": name, "Shape": {"Cuboid": {"size": [1, 1, 1]}}, "Transform": {"translation": at}});
    let down = |ids: &[Id]| json!({"do": "put_down", "ids": ids});
    let floor = json!({"Shape": {"Cuboid": {"size": [10, 2, 10]}}});
    stage.engine.spawn(floor);
    let alone = stage.engine.spawn(cube("Alone", [50.0, 5.0, 50.0]));
    stage.refuses(&[(down(&[alone]), "nothing below")]);
    let low = stage.engine.spawn(cube("Low", [0.0, 3.0, 0.0]));
    let high = stage.engine.spawn(cube("High", [0.5, 4.0, 0.0]));
    stage.engine.call(down(&[low, high]));
    let places = |stage: &mut Stage| [stage.at("Low"), stage.at("High")];
    let stand = [[0, 150, 0], [50, 250, 0]];
    assert_eq!(places(&mut stage), stand);
    // Sunk in a little, it comes up.
    stage.engine.call(json!({"do": "set", "id": low, "component": "Transform", "path": "translation.y", "value": 1.25}));
    stage.engine.call(down(&[low]));
    assert_eq!(places(&mut stage), stand);

    let camera = (stage.engine).spawn(json!({"Camera3d": {}, "Follow": {"target": high}}));
    let inside = json!([{"signal": "touched", "target": high, "function": "ring"}]);
    let inside = json!({"Connections": inside});
    (stage.engine).call(json!({"do": "insert", "id": low, "components": inside}));
    let before = stage.engine.scene();
    let pack = |ids: &[Id], file: &str| json!({"do": "pack", "ids": ids, "file": file});
    let Reply::Spawned(pile) = stage.engine.call(pack(&[low, high], "scenes/pile.bsn")) else {
        panic!("pack answers with the id of the instance");
    };
    assert_eq!(places(&mut stage), stand);
    let there = stage.engine.get(pile).components;
    assert_eq!(there["Instance"], "scenes/pile.bsn");
    assert_eq!(there["Transform"]["translation"], json!([0.25, 1.0, 0.0]));
    // What named it does so still, from outside and from inside.
    let [new_low, new_high] = ["Low", "High"].map(|name| stage.id(name));
    let follow = stage.engine.get(camera).components["Follow"]["target"].clone();
    assert_eq!(follow, json!(new_high));
    let connection = stage.engine.get(new_low).components["Connections"][0]["target"].clone();
    assert_eq!(connection, json!(new_high));
    // Another one of it.
    (stage.engine).spawn(json!({"Instance": "scenes/pile.bsn"}));
    let scene = stage.engine.scene();
    let lows = (scene.iter()).filter(|entity| entity.name.as_deref() == Some("Low"));
    assert_eq!(lows.count(), 2);
    stage.undo();
    stage.undo();
    assert_eq!(stage.engine.scene(), before);

    let other = "scenes/other.bsn";
    stage.refuses(&[
        (pack(&[low], other), "not packed with it"),
        (pack(&[low, high], "scenes/pile.bsn"), "already"),
        (pack(&[low, high], "../pile.bsn"), "new scene file"),
        (pack(&[], other), "at least one"),
    ]);
    assert!(!stage.dir.path().join(other).exists());
}

impl Stage {
    /// Two metres high, with its front along -Z.
    fn person(&mut self, at: [f32; 3], turned: [f32; 4]) -> Id {
        let place = json!({"translation": at, "rotation": turned});
        let form = json!({"Cuboid": {"size": [0.6, 2, 0.4]}});
        (self.engine).spawn(json!({"Shape": form, "Transform": place}))
    }

    fn frame(&mut self, more: Value) -> Framed {
        match self.engine.call(with(json!({"do": "frame"}), more)) {
            Reply::Framed(framed) => framed,
            other => panic!("{other:?}"),
        }
    }

    fn seen(&mut self, more: Value) -> Vec<Seen> {
        match self.engine.call(with(json!({"do": "look"}), more)) {
            Reply::Seen(seen) => seen,
            other => panic!("{other:?}"),
        }
    }
}

const AHEAD: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const BACK: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

#[test]
fn a_camera_frames_whom_it_is_about() {
    let mut stage = Stage::new(Engine::new());
    let ann = stage.person([0.0, 1.0, 0.0], AHEAD);
    let bob = stage.person([0.0, 1.0, -3.0], BACK);
    // Another one is the game's.
    stage
        .engine
        .spawn(json!({"Camera3d": {}, "Transform": {"translation": [0, 0, 90]}}));
    let camera = (stage.engine).spawn(json!({"Name": "Camera", "Camera3d": {}}));
    // The shot and its angle; on which side of Ann the camera is, along X and Z; and how much of the picture's height all of
    // her would take, at least and at most.
    let rows = [
        ("full", 0.0, [0, -1], [0.7, 0.95]),
        ("wide", 0.0, [0, -1], [0.3, 0.45]),
        ("medium", 180.0, [0, 1], [1.2, 1.9]),
        ("close_up", 90.0, [1, 0], [2.0, 5.0]),
        ("full", -90.0, [-1, 0], [0.7, 0.95]),
    ];
    for (shot, around, side, [least, most]) in rows {
        let framed =
            stage.frame(json!({"id": camera, "on": [ann], "shot": shot, "around": around}));
        let [x, _, z] = stage.at("Camera");
        let signs = [x, z].map(|along| if along.abs() > 1 { along.signum() } else { 0 });
        assert_eq!(signs, side, "{shot}");
        let is_behind_bob = side == [0, -1] && framed.distance > 3.5;
        assert_eq!(framed.hidden_by, is_behind_bob.then_some(bob), "{shot}");
        let seen = stage.seen(json!({"camera": camera}));
        let ann = seen.iter().find(|seen| seen.id == ann).unwrap();
        let share = 1.0 / (ann.distance * (45.0_f32 / 2.0).to_radians().tan());
        assert!((least..most).contains(&share), "{shot}: {share}");
        assert!(ann.rect[0] < 640.0 && ann.rect[2] > 640.0, "{shot}");
    }
    let was = stage.at("Camera");
    stage.frame(json!({"id": camera, "on": [ann, bob], "above": 45, "around": 90}));
    assert!(stage.at("Camera")[1] > 200);
    assert_eq!(stage.seen(json!({"camera": camera})).len(), 2);
    stage.undo();
    assert_eq!(stage.at("Camera"), was);

    // From behind Ann's right shoulder, who looks at Bob: she is on the left of the picture.
    stage.frame(json!({"id": camera, "on": [bob], "over": ann}));
    let [x, y, z] = stage.at("Camera");
    assert!(x > 10 && y > 150 && z > 20, "{x} {y} {z}");
    let seen = stage.seen(json!({"camera": camera}));
    let rect = |id: Id| seen.iter().find(|seen| seen.id == id).unwrap().rect;
    assert!(rect(ann)[0] < rect(bob)[0] && rect(ann)[2] < rect(bob)[2]);

    stage.refuses(&[
        (
            json!({"do": "frame", "id": ann, "on": [bob]}),
            "no Camera3d",
        ),
        (
            json!({"do": "frame", "id": camera, "on": []}),
            "at least one",
        ),
        (
            json!({"do": "frame", "id": camera, "on": [ann], "above": 90}),
            "89",
        ),
        (
            json!({"do": "use_camera", "id": camera}),
            "without an editor",
        ),
    ]);
}

#[test]
fn a_game_is_seen_through_its_shots() {
    let mut stage = Stage::new(Engine::new());
    let ann = stage.person([0.0, 1.0, 0.0], AHEAD);
    // The first is the game's own.
    let [_, near, far] = [5.0, 20.0, 60.0].map(|z| {
        let place = json!({"translation": [0, 1, z]});
        (stage.engine).spawn(json!({"Camera3d": {}, "Transform": place}))
    });
    let list = json!([{"camera": near, "seconds": 0.05}, {"camera": far, "seconds": 0.1}]);
    let reel = (stage.engine).spawn(json!({"Shots": {"playing": true, "list": list}}));
    let distance = |stage: &mut Stage| {
        let seen = stage.seen(json!({}));
        let seen = seen.iter().find(|seen| seen.id == ann).unwrap();
        seen.distance.round() as i32
    };
    let step = |stage: &mut Stage, ticks: u32| {
        (stage.engine).call(json!({"do": "step", "ticks": ticks}));
        distance(stage)
    };
    let playing = |stage: &mut Stage| stage.engine.get(reel).components["Shots"]["playing"].clone();
    stage.engine.call(json!({"do": "pause"}));
    assert_eq!(distance(&mut stage), 5);
    let seen = [(); 11].map(|()| step(&mut stage, 1));
    assert_eq!(seen, [20, 20, 20, 60, 60, 60, 60, 60, 60, 5, 5]);
    assert_eq!(playing(&mut stage), json!(false));
    stage.engine.call(json!({"do": "stop"}));
    assert_eq!(playing(&mut stage), json!(true));
    assert_eq!(distance(&mut stage), 5);

    // Looped, it begins again.
    stage.engine.call(
        json!({"do": "set", "id": reel, "component": "Shots", "path": "looped", "value": true}),
    );
    stage.engine.call(json!({"do": "pause"}));
    assert_eq!(step(&mut stage, 11), 20);

    // From the camera before it, slowly at both ends, as it does each time.
    stage.engine.call(json!({"do": "stop"}));
    let list =
        json!([{"camera": near, "seconds": 0.05}, {"camera": far, "seconds": 0.2, "glide": 0.1}]);
    stage.engine.call(
        json!({"do": "insert", "id": reel, "components": {"Shots": {"playing": true, "list": list}}}),
    );
    for _ in 0..2 {
        stage.engine.call(json!({"do": "pause"}));
        let seen = [(); 11].map(|()| step(&mut stage, 1));
        assert_eq!(seen, [20, 20, 20, 20, 23, 30, 40, 50, 57, 60, 60]);
        stage.engine.call(json!({"do": "stop"}));
    }

    for (shot, why) in [
        (json!({"camera": 1, "seconds": 0}), "longer than 0"),
        (json!({"camera": 1, "seconds": 1, "glide": 2}), "glide"),
    ] {
        let bad = json!({"do": "spawn", "components": {"Shots": {"list": [shot]}}});
        let bad = stage.engine.refused(bad);
        assert!(matches!(bad, CommandError::BadValue(text) if text.contains(why)));
    }
}

#[test]
fn the_view_looks_through_a_camera_and_moves_it() {
    let mut stage = Stage::new(Engine::with_view());
    let place = json!({"translation": [1, 2, 3]});
    let camera =
        (stage.engine).spawn(json!({"Name": "Camera", "Camera3d": {}, "Transform": place}));
    let was = [100, 200, 300];
    let eye = stage.engine.eye();
    (stage.engine).call(json!({"do": "use_camera", "id": camera, "ratio": 2.39}));
    let through = stage.engine.status().through.unwrap();
    assert_eq!((through.id, through.ratio), (camera, Some(2.39)));
    let hundredths = |stage: &mut Stage| {
        let eye = stage.engine.eye().translation * 100.0;
        eye.to_array().map(|number| number.round() as i32)
    };
    assert_eq!(hundredths(&mut stage), was);

    // Each drag is one step.
    let drag = |stage: &mut Stage| {
        stage.engine.point(600.0, 300.0);
        stage.engine.button(ButtonState::Pressed);
        for _ in 0..5 {
            stage.engine.motion(20.0, 0.0);
            stage.engine.0.update();
        }
        stage.engine.button(ButtonState::Released);
        stage.engine.0.update();
        let now = stage.at("Camera");
        assert_eq!(hundredths(stage), now);
        now
    };
    let first = drag(&mut stage);
    let second = drag(&mut stage);
    assert!(first != was && second != first);
    for then in [first, was] {
        stage.undo();
        assert_eq!(stage.at("Camera"), then);
        stage.engine.0.update();
        assert_eq!(hundredths(&mut stage), then);
    }

    // A command that moves the camera takes the view along.
    stage.engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": 7}));
    stage.engine.0.update();
    assert_eq!(hundredths(&mut stage), [700, 200, 300]);
    stage.engine.call(json!({"do": "use_camera"}));
    assert_eq!(stage.engine.eye(), eye);
    assert_eq!(stage.at("Camera"), [700, 200, 300]);

    // Without its camera the view is free.
    (stage.engine).call(json!({"do": "use_camera", "id": camera}));
    (stage.engine).call(json!({"do": "despawn", "id": camera}));
    stage.engine.0.update();
    assert_eq!(stage.engine.status().through, None);
    assert_eq!(stage.engine.eye(), eye);
}
