//! Ragdolls: that they follow, give way, fall, lie still and get up, that no joint goes past its end, and that the same
//! hits lead to the same path.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;
use std::time::Duration;

use bevy::math::{Affine3A, Quat, Vec3, vec3};
use bevy::prelude::{Entity, GlobalTransform, Name, Resource, With};
use bevy::time::TimeUpdateStrategy;
use common::Engine;
use locus_engine::TICK_HZ;
use locus_engine::bones::Bones;
use locus_engine::ragdoll::Limb;
use locus_engine::script::Project;
use locus_protocol::Id;
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A person by Rigify's names, 1.7 m high, with hanging arms: the bone above, where a bone begins and which way it goes.
/// Those of the left side are here once.
const PERSON: [(&str, &str, [f32; 3], [f32; 3]); 11] = [
    ("DEF-spine", "", [0.0, 0.95, 0.0], [0.0, 1.0, 0.0]),
    (
        "DEF-spine.001",
        "DEF-spine",
        [0.0, 1.05, 0.0],
        [0.0, 1.0, 0.0],
    ),
    (
        "DEF-spine.003",
        "DEF-spine.001",
        [0.0, 1.2, 0.0],
        [0.0, 1.0, 0.0],
    ),
    (
        "DEF-spine.006",
        "DEF-spine.003",
        [0.0, 1.5, 0.0],
        [0.0, 1.0, 0.0],
    ),
    (
        "DEF-upper_arm.L",
        "DEF-spine.003",
        [0.18, 1.4, 0.0],
        [0.15, -1.0, 0.0],
    ),
    (
        "DEF-forearm.L",
        "DEF-upper_arm.L",
        [0.22, 1.13, 0.0],
        [0.1, -1.0, 0.1],
    ),
    (
        "DEF-hand.L",
        "DEF-forearm.L",
        [0.245, 0.88, 0.025],
        [0.0, -1.0, 0.0],
    ),
    (
        "DEF-thigh.L",
        "DEF-spine",
        [0.1, 0.93, 0.0],
        [0.0, -1.0, 0.03],
    ),
    (
        "DEF-shin.L",
        "DEF-thigh.L",
        [0.1, 0.5, 0.013],
        [0.0, -1.0, -0.03],
    ),
    (
        "DEF-foot.L",
        "DEF-shin.L",
        [0.1, 0.08, 0.0],
        [0.0, -0.4, 1.0],
    ),
    (
        "DEF-toe.L",
        "DEF-foot.L",
        [0.1, 0.03, 0.13],
        [0.0, 0.0, 1.0],
    ),
];

/// How far a bone may turn against the one above it: about its length, and in all other ways together, in degrees.
const ENDS: [(&str, &str, f32, f32); 4] = [
    ("DEF-upper_arm", "DEF-spine.003", 80.0, 161.0),
    ("DEF-forearm", "DEF-upper_arm", 70.0, 135.3),
    ("DEF-thigh", "DEF-spine", 40.0, 142.4),
    ("DEF-shin", "DEF-thigh", 5.0, 125.1),
];

fn person() -> Vec<u8> {
    let mut bones: Vec<(String, String, Vec3, Quat)> = Vec::new();
    for (side, way) in [(".L", 1.0), (".R", -1.0)] {
        for (name, above, at, along) in PERSON {
            let [name, above] = [name, above].map(|name| name.replace(".L", side));
            if bones.iter().all(|bone| bone.0 != name) {
                let mirror = vec3(way, 1.0, 1.0);
                let along = Vec3::from(along).normalize() * mirror;
                let turn = Quat::from_rotation_arc(Vec3::Y, along);
                bones.push((name, above, Vec3::from(at) * mirror, turn));
            }
        }
    }
    let nodes: Vec<Value> = (bones.iter())
        .map(|(name, above, at, turn)| {
            let up = bones.iter().find(|bone| bone.0 == *above);
            let (from, base) = up.map_or((Vec3::ZERO, Quat::IDENTITY), |up| (up.2, up.3));
            let below = |index: &usize| bones[*index].1 == *name;
            let children: Vec<usize> = (0..bones.len()).filter(below).collect();
            json!({
                "name": name,
                "translation": (base.inverse() * (*at - from)).to_array(),
                "rotation": (base.inverse() * *turn).to_array(),
                "children": children,
            })
        })
        .collect();
    let joints: Vec<usize> = (0..nodes.len()).collect();
    glb(json!(nodes), json!({"skins": [{"joints": joints}]}))
}

/// Three boxes in a row, and what their bones say of it.
fn chain() -> Vec<u8> {
    let link = |name: &str, more: Value| {
        let mut said = json!({"Solid": {"At": {"shape": {"Cuboid": {"size": [0.1, 0.3, 0.1]}}, "center": [0, 0.2, 0]}}, "Mass": 2.0});
        said.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!({"name": name, "translation": [0, 0.4, 0], "extras": {"locus": said}})
    };
    let mut links = [
        link("One", json!({})),
        link(
            "Two",
            json!({"Joint": {"min": [-30, 0, 0], "max": [0, 0, 0]}}),
        ),
        link(
            "Three",
            json!({"Joint": {"min": [0, 0, -20], "max": [0, 0, 20]}}),
        ),
    ];
    links[0]["children"] = json!([1]);
    links[1]["children"] = json!([2]);
    glb(json!(links), json!({}))
}

const SIGNALS: [&str; 4] = ["recovered", "fell", "rested", "stood"];

struct Stage {
    engine: Engine,
    _dir: TempDir,
    doll: Id,
    ear: Id,
    /// What struck, one bone after the other, is its name.
    thud: Id,
    walker: Option<Id>,
}

impl Stage {
    fn new(file: &str, ragdoll: Value, walks: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "person.glb", &person());
        put(dir.path(), "chain.glb", &chain());
        let writes = |name: &str| {
            format!(
                "export function {name}(self: Id): void {{ set(self, \"Name\", `${{get(self, \"Name\")}} {name}`); }}\n"
            )
        };
        let hears = SIGNALS.map(writes).concat();
        let hears = format!(
            "import {{ get, set, type Id }} from \"locus\";\nexport function tick(): void {{}}\n{hears}
            export function struck(self: Id, data: {{ bone: string }}): void {{ set(self, \"Name\", `${{get(self, \"Name\")}} ${{data.bone}}`); }}"
        );
        fs::create_dir_all(dir.path().join("scripts")).unwrap();
        fs::write(dir.path().join("scripts/ear.ts"), hears).unwrap();
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(dir.path().into()));
        engine.spawn(json!({"Solid": {"Of": {"Cuboid": {"size": [40, 2, 40]}}}, "RigidBody": "Static", "Transform": {"translation": [0, -1, 0]}}));
        let ear = engine.spawn(json!({"Name": "-", "Script": {"file": "scripts/ear.ts"}}));
        let thud = engine.spawn(json!({"Name": "-", "Script": {"file": "scripts/ear.ts"}}));
        let mut connections = SIGNALS
            .map(|name| json!({"signal": name, "target": ear, "function": name}))
            .to_vec();
        connections.push(json!({"signal": "struck", "target": thud, "function": "struck"}));
        let mut parts = json!({"Model": file, "Ragdoll": ragdoll, "Connections": connections});
        let walker = walks.then(|| {
            let solid = json!({"Of": {"Capsule": {"radius": 0.2, "length": 1.2}}});
            engine.spawn(
                json!({"Character": {}, "Solid": solid, "Transform": {"translation": [0, 0.8, 0]}}),
            )
        });
        if walks {
            parts["Transform"] = json!({"translation": [0, -0.8, 0]});
        }
        let answer = engine.call(json!({"do": "spawn", "parent": walker, "components": parts}));
        let locus_protocol::Reply::Spawned(doll) = answer else {
            panic!("{answer:?}")
        };
        engine.call(json!({"do": "pause"}));
        Self {
            engine,
            _dir: dir,
            doll,
            ear,
            thud,
            walker,
        }
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
        self.engine.0.update();
    }

    fn set(&mut self, path: &str, value: Value) {
        let doll = self.doll;
        self.engine.call(
            json!({"do": "set", "id": doll, "component": "Ragdoll", "path": path, "value": value}),
        );
    }

    fn hit(&mut self, bone: &str, impulse: [f32; 3]) {
        self.set("hit", json!({"bone": bone, "impulse": impulse, "at": null}));
    }

    fn component(&mut self, id: Id, name: &str) -> Value {
        self.engine.get(id).components[name].clone()
    }

    fn heard(&mut self) -> String {
        let ear = self.ear;
        self.component(ear, "Name").as_str().unwrap()[1..]
            .trim()
            .into()
    }

    fn state(&mut self) -> Value {
        let doll = self.doll;
        self.component(doll, "Ragdoll")["state"].clone()
    }

    fn place(&mut self, bone: &str) -> Affine3A {
        let id = self.engine.named(bone);
        let world = self.engine.0.world_mut();
        let mut places = world.query::<(&Name, &GlobalTransform)>();
        let there = places.iter(world).find(|(name, _)| name.as_str() == bone);
        let there = there.map(|(_, place)| place.affine());
        // One that is no piece, such as a hand, has no entity.
        let mut figures = world.query::<(Entity, &Bones)>();
        let mut folded = (figures.iter(world)).flat_map(|(figure, bones)| bones.all_folded(figure));
        let place = there.or_else(|| folded.find(|(own, ..)| *own == id)?.2.seen(world));
        place.unwrap_or_else(|| panic!("no {bone}"))
    }

    fn at(&mut self, bone: &str) -> Vec3 {
        self.place(bone).translation.into()
    }

    fn turn(&mut self, bone: &str) -> Quat {
        self.place(bone).to_scale_rotation_translation().1
    }

    /// All bones of the person.
    fn pose(&mut self) -> Vec<(String, Vec3, Quat)> {
        let mut pose: Vec<(String, Vec3, Quat)> = Vec::new();
        for (name, ..) in PERSON {
            for side in [".L", ".R"] {
                let name = name.replace(".L", side);
                if pose.iter().all(|(other, ..)| *other != name) {
                    pose.push((name.clone(), self.at(&name), self.turn(&name)));
                }
            }
        }
        pose
    }

    fn bodies(&mut self) -> usize {
        let world = self.engine.0.world_mut();
        world.query_filtered::<(), With<Limb>>().iter(world).count()
    }
}

/// The most that a bone is away from where it was, in metres, and turned, in radians.
fn apart(one: &[(String, Vec3, Quat)], two: &[(String, Vec3, Quat)]) -> (f32, f32) {
    let each = one.iter().zip(two);
    each.fold((0.0, 0.0), |(far, turned), (one, two)| {
        (
            far.max(one.1.distance(two.1)),
            turned.max(one.2.angle_between(two.2)),
        )
    })
}

/// How a bone turned from its rest against the one above: about its length, and all but that.
fn twist_and_swing(rest: Quat, now: Quat) -> (f32, f32) {
    let turn = rest.inverse() * now;
    let turn = if turn.w < 0.0 { -turn } else { turn };
    let twist = 2.0 * turn.y.atan2(turn.w);
    let swing = turn * Quat::from_rotation_y(twist).inverse();
    (
        twist.to_degrees(),
        swing.angle_between(Quat::IDENTITY).to_degrees(),
    )
}

#[test]
fn it_follows_its_animation_and_comes_back_from_a_hit() {
    let mut stage = Stage::new("person.glb", json!({}), false);
    stage.step(1);
    let rest = stage.pose();
    assert_eq!(stage.bodies(), 0);
    stage.set("state", json!("Driven"));
    stage.step(60);
    assert_eq!(stage.bodies(), 14);
    let (far, turned) = apart(&rest, &stage.pose());
    // The feet stand on the ground, which holds them.
    assert!(far < 0.04 && turned < 0.15, "{far} {turned}");

    // To its left, which is -X as it looks to -Z.
    stage.hit("DEF-spine.003", [-30.0, 0.0, 0.0]);
    let (mut most, mut chest) = (0.0_f32, 0.0_f32);
    for _ in 0..30 {
        stage.step(1);
        most = most.max(apart(&rest, &stage.pose()).0);
        chest = chest.min(stage.at("DEF-spine.003").x);
    }
    assert!(chest < -0.03 && most < 0.5, "{chest} {most}");
    let doll = stage.doll;
    assert_eq!(stage.component(doll, "Ragdoll")["hit"], Value::Null);
    assert_eq!((stage.state(), stage.heard()), (json!("Driven"), "".into()));
    stage.step(90);
    assert_eq!(
        (stage.state(), stage.heard()),
        (json!("Animated"), "recovered".into())
    );
    assert_eq!(stage.bodies(), 0);
    let (far, turned) = apart(&rest, &stage.pose());
    assert!(far < 1e-4 && turned < 1e-3, "{far} {turned}");
}

/// Its limbs are inside the capsule of the `Character` and go as fast as it does, and it must not hold them up.
#[test]
fn a_character_that_is_hit_as_it_walks_gives_way_without_a_jerk() {
    let mut stage = Stage::new("person.glb", json!({}), true);
    let walker = stage.walker.unwrap();
    stage
        .engine
        .call(json!({"do": "insert", "id": walker, "components": {"Steer": {"go": [0, 1]}}}));
    stage.step(60);
    let chest = "DEF-spine.003";
    let (front, mut before) = (stage.turn(chest), stage.pose());
    stage.hit("DEF-upper_arm.L", [50.0, 0.0, -15.0]);
    let (mut most, mut turned) = ((0.0, 0.0), 0.0_f32);
    for _ in 0..90 {
        stage.step(1);
        let now = stage.pose();
        let (far, by) = apart(&before, &now);
        most = (f32::max(most.0, far), f32::max(most.1, by));
        turned = turned.max(stage.turn(chest).angle_between(front));
        before = now;
    }
    // It walks 8 cm a tick.
    assert!(most.0 < 0.15 && most.1 < 0.3, "{most:?}");
    assert!((0.02..0.7).contains(&turned), "{turned}");
    assert_eq!(stage.heard(), "recovered");
}

#[test]
fn no_joint_goes_past_its_end() {
    // The arm over the head and turned about, which Avian's own limits let go past their ends (`spikes/ragdoll`).
    let hits = [
        ("DEF-hand.L", [-6.0, 6.0, 0.0]),
        ("DEF-hand.R", [0.0, 6.0, 6.0]),
        ("DEF-forearm.L", [0.0, 12.0, 12.0]),
        ("DEF-foot.L", [0.0, 5.0, -25.0]),
        ("DEF-foot.R", [12.0, 6.0, 0.0]),
        ("DEF-shin.R", [0.0, 0.0, -30.0]),
        ("DEF-spine.006", [30.0, 0.0, 0.0]),
        ("DEF-spine.003", [0.0, 0.0, 120.0]),
        ("DEF-spine", [-90.0, 60.0, 0.0]),
    ];
    // Under the weight of the whole body a knee goes this much farther, for a moment.
    const SLACK: f32 = 24.0;
    for (bone, impulse) in hits {
        let mut stage = Stage::new("person.glb", json!({}), false);
        stage.step(1);
        let joints: Vec<(String, String, f32, f32)> = (ENDS.iter())
            .flat_map(|(name, above, twist, swing)| {
                [".L", ".R"].map(|side| {
                    let sided = |name: &str| match name.contains("spine") {
                        true => name.to_owned(),
                        false => format!("{name}{side}"),
                    };
                    (sided(name), sided(above), *twist, *swing)
                })
            })
            .collect();
        let between = |stage: &mut Stage, name: &str, above: &str| {
            stage.turn(above).inverse() * stage.turn(name)
        };
        let rest: Vec<Quat> = (joints.iter())
            .map(|(name, above, ..)| between(&mut stage, name, above))
            .collect();
        stage.set("state", json!("Limp"));
        stage.hit(bone, impulse);
        for tick in 0..90 {
            stage.step(1);
            for ((name, above, twist, swing), rest) in joints.iter().zip(&rest) {
                let now = between(&mut stage, name, above);
                let (twisted, swung) = twist_and_swing(*rest, now);
                // Swung far, a small turn to the side is measured as a large twist.
                let fair = (swung.to_radians() / 2.0).cos();
                assert!(
                    twisted.abs() * fair < twist * fair + SLACK && swung < swing + SLACK,
                    "{bone} hit, tick {tick}: {name} is twisted {twisted} and swung {swung}"
                );
            }
            for side in ["L", "R"] {
                // A knee bends backwards alone. Bent far it says nothing, as the thigh rolls.
                let [hip, knee, foot] =
                    ["thigh", "shin", "foot"].map(|name| stage.at(&format!("DEF-{name}.{side}")));
                let front = stage.turn(&format!("DEF-thigh.{side}")) * Vec3::NEG_Z;
                let ahead =
                    (foot - knee).normalize().dot(front) - (knee - hip).normalize().dot(front);
                assert!(ahead.abs() < 1.2, "{bone} hit, tick {tick}: {ahead}");
            }
        }
    }
}

#[test]
fn a_hard_hit_has_it_fall_lie_still_and_get_up() {
    for impulse in [[0.0, 0.0, 160.0], [0.0, 0.0, -160.0], [180.0, 0.0, 30.0]] {
        let mut stage = Stage::new("person.glb", json!({}), true);
        let walker = stage.walker.unwrap();
        stage.step(10);
        stage.hit("DEF-spine.003", impulse);
        stage.step(300);
        assert_eq!(stage.heard(), "fell rested", "{impulse:?}");
        assert_eq!(stage.state(), "Limp");
        let thud = stage.thud;
        let struck = stage.component(thud, "Name").as_str().unwrap()[1..].to_owned();
        let count = |bone: &str| struck.matches(bone).count();
        assert!((1..9).contains(&count("spine")), "{impulse:?}: {struck}");
        assert!(count("hand") + count("arm") > 0, "{impulse:?}: {struck}");
        let lies = stage.pose();
        for (bone, at, _) in &lies {
            assert!((0.0..0.45).contains(&at.y), "{impulse:?}: {bone} at {at}");
        }
        stage.step(60);
        let (far, turned) = apart(&lies, &stage.pose());
        assert!(far < 1e-3 && turned < 1e-2, "{impulse:?}: {far} {turned}");
        // The character went along, and does not walk.
        let steer = |ahead: f32| json!({"do": "insert", "id": walker, "components": {"Steer": {"go": [0, ahead]}}});
        stage.engine.call(steer(1.0));
        stage.step(30);
        let hips = stage.at("DEF-spine");
        let place = stage.component(walker, "Transform")["translation"].clone();
        let [x, y, z] = [0, 1, 2].map(|axis| place[axis].as_f64().unwrap() as f32);
        assert!(
            hips.with_y(0.0).distance(vec3(x, 0.0, z)) < 0.02 && (y - 0.8).abs() < 0.03,
            "{impulse:?}: {place} for hips at {hips}"
        );
        stage.engine.call(steer(0.0));

        stage.set("state", json!("GettingUp"));
        let (mut before, mut most) = (stage.pose(), 0.0_f32);
        for _ in 0..200 {
            stage.step(1);
            let now = stage.pose();
            most = most.max(apart(&before, &now).0);
            before = now;
        }
        // Six metres a second, of a hand.
        assert!(most < 0.1, "{impulse:?}: {most}");
        assert_eq!(stage.heard(), "fell rested stood", "{impulse:?}");
        assert_eq!((stage.state(), stage.bodies()), (json!("Animated"), 0));
        let (hips, head) = (stage.at("DEF-spine"), stage.at("DEF-spine.006"));
        assert!((hips.y - 0.95).abs() < 0.03 && (head.y - 1.5).abs() < 0.03);
        stage.engine.call(steer(1.0));
        stage.step(60);
        assert!(stage.at("DEF-spine").distance(hips) > 1.0, "{impulse:?}");
    }
}

#[test]
fn bones_say_themselves_what_they_are() {
    let mut stage = Stage::new("chain.glb", json!({"state": "Limp"}), false);
    stage.step(1);
    assert_eq!(stage.bodies(), 3);
    let rest = stage.turn("One").inverse() * stage.turn("Two");
    stage.hit("Three", [6.0, 0.0, 6.0]);
    for tick in 0..240 {
        stage.step(1);
        let two = rest.inverse() * stage.turn("One").inverse() * stage.turn("Two");
        let three = rest.inverse() * stage.turn("Two").inverse() * stage.turn("Three");
        for (name, turn, axis, ends) in [
            ("Two", two, Vec3::X, [-30.0, 0.0]),
            ("Three", three, Vec3::Z, [-20.0, 20.0]),
        ] {
            let turn = if turn.w < 0.0 { -turn } else { turn };
            let turn = turn.to_scaled_axis() * 180.0 / std::f32::consts::PI;
            let along = turn.dot(axis);
            let aside = (turn - axis * along).length();
            assert!(
                along > ends[0] - 10.0 && along < ends[1] + 10.0 && aside < 10.0,
                "tick {tick}: {name} is turned {turn}"
            );
        }
    }
    assert_eq!(stage.heard(), "rested");
    let up = stage.at("Three").y;
    assert!((0.0..0.15).contains(&up), "{up}");
    // Nothing of it stays, and it stands as it did.
    stage.engine.call(json!({"do": "stop"}));
    stage.engine.0.update();
    assert_eq!(stage.bodies(), 0);
    assert!((stage.at("Three").y - 1.2).abs() < 1e-3);
}

#[test]
fn what_cannot_be_a_ragdoll_is_refused() {
    let mut stage = Stage::new("person.glb", json!({}), false);
    let dir = stage._dir.path().to_owned();
    put(
        &dir,
        "cube.glb",
        &glb(json!([{"name": "Box", "mesh": 0}]), json!({})),
    );
    let rows = [
        (
            json!({"Model": "cube.glb", "Ragdoll": {}}),
            "it has [\"Box\"",
        ),
        (json!({"Ragdoll": {"mass": 0}}), "above zero"),
        (json!({"Ragdoll": {"balance": -1}}), "above zero"),
        (json!({"Ragdoll": {"state": "Asleep"}}), "Asleep"),
    ];
    for (components, reason) in rows {
        let spawn = json!({"do": "spawn", "components": components});
        let error = stage.engine.refused(spawn).to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[derive(Resource, Default)]
struct Path(Vec<[u32; 7]>);

#[test]
fn the_same_hits_lead_to_the_same_path() {
    // How long the frames are, in ticks.
    let paces: [&[f64]; 4] = [&[1.0], &[1.0], &[0.3, 2.5, 1.2], &[4.0, 0.1]];
    const TICKS: usize = 240;
    let mut played = Vec::new();
    for frames in paces {
        let mut stage = Stage::new("person.glb", json!({}), true);
        let app = &mut stage.engine.0;
        app.init_resource::<Path>().add_systems(
            bevy::prelude::FixedLast,
            |bones: bevy::prelude::Query<
                (&avian3d::prelude::Position, &avian3d::prelude::Rotation),
                With<Limb>,
            >,
             mut path: bevy::prelude::ResMut<Path>| {
                path.0.extend(bones.iter().map(|(at, turn)| {
                    let ([x, y, z], [a, b, c, d]) = (at.0.to_array(), turn.0.to_array());
                    [x, y, z, a, b, c, d].map(f32::to_bits)
                }));
            },
        );
        stage.hit("DEF-spine.003", [140.0, 0.0, 30.0]);
        stage
            .engine
            .ask(common::command(json!({"do": "play"})))
            .unwrap();
        for ticks in frames.iter().cycle() {
            let frame = Duration::from_secs_f64(ticks / TICK_HZ);
            let app = &mut stage.engine.0;
            app.insert_resource(TimeUpdateStrategy::ManualDuration(frame));
            app.update();
            if app.world().resource::<Path>().0.len() >= TICKS * 14 {
                break;
            }
        }
        let mut path = std::mem::take(&mut stage.engine.0.world_mut().resource_mut::<Path>().0);
        path.truncate(TICKS * 14);
        played.push(path);
    }
    for (index, path) in played.iter().enumerate() {
        let mut each = path.iter().zip(&played[0]);
        let other = each.position(|(one, two)| one != two);
        assert_eq!(other.map(|at| at / 14), None, "frames {index}");
    }
}
