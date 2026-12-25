//! Playtests of small worlds: where a character and the camera behind it can go and where not, with the numbers that their
//! geometry gives.

mod common;

use std::time::Duration;

use avian3d::prelude::{Collider, SimpleCollider, TrimeshFlags};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use common::{Engine, command};
use locus_engine::TICK_HZ;
use locus_engine::character::{Character, Stance, Steer};
use locus_protocol::{Entity as Shown, Id, Mode};
use serde_json::{Value, json};

/// Of the character's middle, over flat ground: half of its 1.8 m, and the room it leaves.
const STANDS: f32 = 0.91;
const RADIUS: f32 = 0.4;
/// At 5 m/s, which it gets to by 40 m/s a second in the first 8 ticks.
const IN_A_SECOND: f32 = 4.728;

fn solid(size: [f32; 3], at: [f32; 3]) -> Value {
    json!({"Shape": {"Cuboid": {"size": size}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": at}})
}

/// A block from this z on to the far side, as wide as the world.
fn block(face: f32, height: f32) -> Value {
    solid([20.0, height, 10.0], [0.0, height / 2.0, face - 5.0])
}

/// Rises away from the character, from z = -2 on.
fn ramp(degrees: f32) -> Value {
    let turn = Quat::from_rotation_x(degrees.to_radians());
    let at = vec3(0.0, 0.0, -2.0) + turn * vec3(0.0, -0.5, -5.0);
    let mut ramp = solid([20.0, 1.0, 10.0], at.into());
    ramp["Transform"]["rotation"] = json!(turn.to_array());
    ramp
}

fn stairs(rise: f32, tread: f32, count: u16) -> Vec<Value> {
    let step = |index: u16| block(-2.0 - tread * f32::from(index), rise * f32::from(index + 1));
    (0..count).map(step).collect()
}

struct World {
    engine: Engine,
    who: Id,
}

impl World {
    /// With a floor, these, and a character that is given last.
    fn new(others: Vec<Value>, at: [f32; 3]) -> Self {
        Self::with(others, at, json!({}))
    }

    fn with(others: Vec<Value>, at: [f32; 3], settings: Value) -> Self {
        let mut engine = Engine::new();
        engine.spawn(json!({"Shape": {"Plane": {"size": [60, 60]}}, "Solid": "AsSeen", "RigidBody": "Static"}));
        for other in others {
            engine.spawn(other);
        }
        let who = engine.spawn(json!({"Character": settings, "Shape": {"Capsule": {"radius": RADIUS, "length": 1}}, "Transform": {"translation": at}}));
        engine.enter(Mode::Paused);
        Self { engine, who }
    }

    fn steer(&mut self, steer: Value) {
        let id = self.who;
        self.engine
            .call(json!({"do": "insert", "id": id, "components": {"Steer": steer}}));
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    fn at(&mut self, id: Id) -> Vec3 {
        let at = &self.engine.get(id).components["Transform"]["translation"];
        serde_json::from_value(at.clone()).unwrap()
    }

    fn me(&mut self) -> Vec3 {
        self.at(self.who)
    }

    fn stance(&mut self) -> Value {
        self.engine.get(self.who).components["Stance"].clone()
    }

    fn stands(&mut self) -> bool {
        !self.stance()["ground"].is_null()
    }

    /// The highest that it gets in these ticks.
    fn top(&mut self, ticks: u32) -> f32 {
        let heights = (0..ticks).map(|_| {
            self.step(1);
            self.me().y
        });
        heights.fold(f32::MIN, f32::max)
    }
}

fn close(is: Vec3, expected: [f32; 3], within: f32, what: &str) {
    let expected = Vec3::from(expected);
    assert!(
        (is - expected).abs().max_element() < within,
        "{what}: {is}, not {expected}"
    );
}

/// What is there, how it steers, for how many ticks, and where it is then, within how much.
type Row = (&'static str, Vec<Value>, Value, u32, [f32; 3], f32);

#[test]
fn where_it_can_go_and_where_not() {
    let sin = |degrees: f32| degrees.to_radians().sin();
    let cos = |degrees: f32| degrees.to_radians().cos();
    // Over a slope the round end touches beside the lowest point, so the middle is higher.
    let over = |degrees: f32| STANDS + (RADIUS + 0.01) * (1.0 / cos(degrees) - 1.0);
    let on_ramp = |degrees: f32, along: f32| {
        [
            0.0,
            sin(degrees) * along + over(degrees),
            -2.0 - cos(degrees) * along,
        ]
    };
    let stop = -2.0 + RADIUS + 0.01;
    let tiles = |at: fn(f32) -> [f32; 3]| {
        (-9..9)
            .map(|index| solid([1.0; 3], at(index as f32)))
            .collect::<Vec<_>>()
    };
    let ahead = json!({"go": [0, 1]});
    let rows: Vec<Row> = vec![
        (
            "flat ground",
            vec![],
            ahead.clone(),
            60,
            [0.0, STANDS, -IN_A_SECOND],
            0.002,
        ),
        (
            "half as much",
            vec![],
            json!({"go": [0, 0.5]}),
            60,
            [0.0, STANDS, -2.44],
            0.02,
        ),
        (
            "a diagonal is no faster",
            vec![],
            json!({"go": [1, 1]}),
            60,
            [IN_A_SECOND * sin(45.0), STANDS, -IN_A_SECOND * sin(45.0)],
            0.002,
        ),
        (
            "by its heading",
            vec![],
            json!({"go": [0, 1], "heading": 90}),
            60,
            [-IN_A_SECOND, STANDS, 0.0],
            0.002,
        ),
        (
            "a step",
            vec![block(-2.0, 0.3)],
            ahead.clone(),
            60,
            [0.0, STANDS + 0.3, -IN_A_SECOND],
            0.1,
        ),
        (
            "a low step",
            vec![block(-2.0, 0.1)],
            ahead.clone(),
            60,
            [0.0, STANDS + 0.1, -IN_A_SECOND],
            0.1,
        ),
        (
            "too high a step",
            vec![block(-2.0, 0.4)],
            ahead.clone(),
            60,
            [0.0, STANDS, stop],
            0.01,
        ),
        (
            "a wall",
            vec![block(-2.0, 3.0)],
            ahead.clone(),
            120,
            [0.0, STANDS, stop],
            0.01,
        ),
        (
            "stairs",
            stairs(0.3, 0.4, 5),
            ahead.clone(),
            90,
            [0.0, STANDS + 1.5, -7.23],
            0.4,
        ),
        (
            "steep stairs",
            stairs(0.3, 0.3, 5),
            ahead.clone(),
            90,
            [0.0, STANDS + 1.5, -7.23],
            0.5,
        ),
        (
            "a slope",
            vec![ramp(40.0)],
            ahead.clone(),
            90,
            on_ramp(40.0, 5.23),
            0.2,
        ),
        (
            "too steep a slope",
            vec![ramp(50.0)],
            ahead.clone(),
            90,
            [
                0.0,
                STANDS,
                -2.0 + (RADIUS + 0.01) * (1.0 / sin(50.0) - 1.0 / 50.0_f32.to_radians().tan()),
            ],
            0.03,
        ),
        (
            "a floor of tiles",
            tiles(|z| [0.0, -0.4, z]),
            ahead.clone(),
            60,
            [0.0, STANDS + 0.1, -IN_A_SECOND],
            0.002,
        ),
        (
            "a wall of blocks, aslant",
            tiles(|x| [x, 0.5, -2.5]),
            json!({"go": [1, 1]}),
            90,
            [7.227 * sin(45.0), STANDS, stop],
            0.05,
        ),
        (
            "too narrow a gap",
            vec![
                solid([4.0, 3.0, 2.0], [-2.35, 1.5, -3.0]),
                solid([4.0, 3.0, 2.0], [2.35, 1.5, -3.0]),
            ],
            ahead.clone(),
            90,
            [0.0, STANDS, -2.0],
            0.5,
        ),
        (
            "a gap",
            vec![
                solid([4.0, 3.0, 2.0], [-2.45, 1.5, -3.0]),
                solid([4.0, 3.0, 2.0], [2.45, 1.5, -3.0]),
            ],
            ahead.clone(),
            90,
            [0.0, STANDS, -7.228],
            0.02,
        ),
        (
            "a corner",
            vec![block(-2.0, 3.0), solid([1.0, 3.0, 20.0], [1.5, 1.5, 0.0])],
            json!({"go": [1, 1]}),
            90,
            [1.0 - RADIUS - 0.01, STANDS, stop],
            0.02,
        ),
        (
            "under a low roof",
            vec![solid([20.0, 1.0, 10.0], [0.0, 2.0, -7.0])],
            ahead.clone(),
            90,
            [0.0, STANDS, -2.0],
            0.5,
        ),
        (
            "under it, crouching",
            vec![solid([20.0, 1.0, 10.0], [0.0, 2.0, -7.0])],
            json!({"go": [0, 1], "crouch": true}),
            120,
            [0.0, STANDS, -3.95],
            0.05,
        ),
        (
            "standing still",
            vec![],
            json!({}),
            600,
            [0.0, STANDS, 0.0],
            1e-4,
        ),
    ];
    for (what, others, steer, ticks, expected, within) in rows {
        // Down to the floor first, or to the tiles.
        let mut world = World::new(others, [0.0, 1.2, 0.0]);
        world.step(30);
        assert!(world.stands(), "{what}");
        world.steer(steer);
        world.step(ticks);
        let me = world.me();
        close(me, expected, within, what);
        assert!(world.stands(), "{what}");
    }
}

#[test]
fn it_keeps_to_the_ground_downhill_and_leaves_it_at_a_cliff() {
    // Down what it is put on top of. The last tells whether it stays on the ground all the way.
    let lowered = |mut solid: Value, by: f32| {
        let y = solid["Transform"]["translation"][1].as_f64().unwrap() as f32;
        solid["Transform"]["translation"][1] = json!(y - by);
        solid
    };
    let rows: Vec<(&str, Vec<Value>, f32, bool)> = vec![
        ("a slope of 40 degrees", vec![ramp(40.0)], 0.0, true),
        ("a slope of 20 degrees", vec![ramp(20.0)], 0.0, true),
        ("stairs", stairs(0.3, 0.4, 8), 0.0, true),
        ("a step", vec![block(-2.0, 0.3)], 0.0, true),
        ("a cliff", vec![block(-2.0, 2.0)], 0.0, false),
        ("a high step", vec![block(-2.0, 0.6)], 0.0, false),
    ];
    for (what, others, by, stays) in rows {
        let others = others.into_iter().map(|solid| lowered(solid, by)).collect();
        let mut world = World::new(others, [0.0, 6.0, -5.0]);
        world.step(120);
        assert!(world.stands(), "{what}");
        world.steer(json!({"go": [0, -1]}));
        let mut stayed = true;
        for _ in 0..120 {
            world.step(1);
            stayed &= world.stands();
        }
        assert_eq!(stayed, stays, "{what}");
        close(world.me(), [0.0, STANDS, 4.0], 1.5, what);
    }
}

#[test]
fn it_climbs_stairs_however_slowly_it_gets_going() {
    for speed in [0.5, 0.9, 1.3, 2.0, 3.1] {
        for acceleration in [1.0, 3.0, 12.0] {
            let settings = json!({"speed": speed, "acceleration": acceleration});
            let mut world = World::with(stairs(0.16, 0.32, 6), [0.0, STANDS, 0.0], settings);
            world.steer(json!({"go": [0, 1]}));
            world.step((60.0 * (5.0 / speed + speed / acceleration)) as u32);
            let me = world.me();
            assert!(
                me[1] > STANDS + 0.95 && me[2] < -4.0,
                "{speed} {acceleration}: {me:?}"
            );
        }
    }
}

#[test]
fn it_slides_off_what_is_too_steep_and_stands_on_what_is_not() {
    for (degrees, stands) in [(30.0, true), (44.0, true), (50.0, false), (70.0, false)] {
        let mut world = World::new(vec![ramp(degrees)], [0.0, 6.0, -4.0]);
        world.step(90);
        let before = world.me();
        world.step(300);
        let after = world.me();
        match stands {
            // Not a hair, however long it stands there.
            true => assert!(before.distance(after) < 1e-3, "{degrees}: {before} {after}"),
            false => assert!((after.y - STANDS).abs() < 0.02, "{degrees}: {after}"),
        }
        assert!(world.stands(), "{degrees}");
    }
}

/// It is on the ground there, else it could never jump out.
#[test]
fn it_stands_between_two_slopes_that_are_too_steep() {
    let mut other = ramp(60.0);
    let turn = Quat::from_rotation_y(180.0_f32.to_radians());
    let slope =
        Quat::from_array(serde_json::from_value(other["Transform"]["rotation"].clone()).unwrap());
    let at = Vec3::from_array(
        serde_json::from_value(other["Transform"]["translation"].clone()).unwrap(),
    );
    other["Transform"]["rotation"] = json!((turn * slope).to_array());
    // The other one rises towards +Z from z = 2 - 3.8, so that they meet below the floor.
    other["Transform"]["translation"] = json!((turn * at - Vec3::Z * 3.8).to_array());
    let mut world = World::new(vec![ramp(60.0), other], [0.0, 3.0, -1.9]);
    world.step(120);
    assert!(world.stands());
    let before = world.me().y;
    world.steer(json!({"jump": true}));
    assert!(world.top(40) > before + 1.0);
}

#[test]
fn a_jump_is_as_high_as_it_says_and_heard_early_and_late() {
    for height in [0.5, 1.2, 3.0] {
        let mut world = World::with(vec![], [0.0, 1.0, 0.0], json!({"jump_height": height}));
        world.step(30);
        world.steer(json!({"jump": true}));
        let top = world.top(100) - STANDS;
        assert!((top - height).abs() < 0.01, "{top}, not {height}");
        assert!(world.stands());
        assert_eq!(world.top(60), world.me().y, "once");
    }

    // Under a roof 2.3 m high it bumps its head, and comes down at once.
    let mut world = World::new(
        vec![solid([5.0, 1.0, 5.0], [0.0, 2.8, 0.0])],
        [0.0, 1.0, 0.0],
    );
    world.step(30);
    world.steer(json!({"jump": true}));
    let top = world.top(30) - STANDS;
    assert!((top - 0.48).abs() < 0.01, "{top}");
    assert!(world.stands());

    // Ticks after it left the edge of a cliff, and whether a jump is still heard. 0.1 s are 6 ticks.
    for (late, heard) in [(1, true), (6, true), (7, false)] {
        let mut world = World::new(vec![block(-2.0, 2.0)], [0.0, 3.0, -3.0]);
        world.step(60);
        world.steer(json!({"go": [0, -1]}));
        while world.stands() {
            world.step(1);
        }
        // The tick that found no ground under it was the last one on it.
        world.step(late - 1);
        let before = world.me().y;
        world.steer(json!({"go": [0, -1], "jump": true}));
        assert_eq!(
            world.top(20) > before + 0.5,
            heard,
            "{late} ticks after the edge"
        );
        if heard {
            // Over the top of its jump.
            world.step(13);
            world.steer(json!({"jump": true}));
            let now = world.me().y;
            assert!(world.top(3) <= now, "no second jump in the air");
        }
    }

    // Ticks before it lands.
    let land = {
        let mut world = World::new(vec![], [0.0, 3.0, 0.0]);
        let mut ticks = 0;
        while !world.stands() {
            world.step(1);
            ticks += 1;
        }
        ticks
    };
    for (early, heard) in [(1, true), (6, true), (8, false)] {
        let mut world = World::new(vec![], [0.0, 3.0, 0.0]);
        world.step(land - early);
        world.steer(json!({"jump": true}));
        world.step(early + 1);
        assert_eq!(
            world.top(20) > STANDS + 0.5,
            heard,
            "{early} ticks before the ground"
        );
    }
}

#[test]
fn it_crouches_and_stands_up_only_where_there_is_room() {
    let roof = solid([4.0, 1.0, 4.0], [0.0, 2.0, 0.0]);
    let mut world = World::new(vec![roof], [0.0, STANDS, 5.0]);
    let tall = |world: &mut World| {
        // Straight down onto its head.
        let me = world.me();
        let form = world.engine.0.world_mut();
        let mut forms = form.query_filtered::<&avian3d::prelude::Collider, With<Character>>();
        let form = forms.single(form).unwrap();
        form.aabb(me, Quat::IDENTITY, 0.0).max.y
    };
    world.step(1);
    assert!((tall(&mut world) - 1.81).abs() < 0.01);
    world.steer(json!({"go": [0, 1], "crouch": true}));
    world.step(150);
    assert!((tall(&mut world) - 1.21).abs() < 0.01);
    close(world.me(), [0.0, STANDS, 0.05], 0.1, "under the roof");
    world.steer(json!({}));
    world.step(30);
    assert_eq!(world.stance()["crouching"], true, "no room");
    world.steer(json!({"go": [0, 1]}));
    world.step(180);
    assert_eq!(world.stance()["crouching"], false);
    assert!((tall(&mut world) - 1.81).abs() < 0.01);
}

/// Goes round in the world, up and down, or turns; by its velocity or by its Transform.
#[derive(Component, Clone, Copy)]
struct Moves {
    linear: Vec3,
    /// Radians a second about the vertical.
    turns: f32,
    by_place: bool,
}

const PLATFORM_TOP: f32 = 1.0;

fn on_platform(moves: Moves) -> (World, Id) {
    let platform = json!({"Shape": {"Cuboid": {"size": [6, 0.5, 6]}}, "Solid": "AsSeen", "RigidBody": "Kinematic", "Transform": {"translation": [0, PLATFORM_TOP - 0.25, 0]}});
    let mut engine = Engine::with(|app| {
        app.add_systems(
            FixedUpdate,
            |time: Res<Time>, mut all: Query<(&Moves, &mut Transform)>| {
                for (moves, mut place) in &mut all {
                    if moves.by_place {
                        place.translation += moves.linear * time.delta_secs();
                        place.rotate_y(moves.turns * time.delta_secs());
                    }
                }
            },
        );
    });
    let platform = engine.spawn(platform);
    let who = engine.spawn(json!({"Character": {}, "Shape": {"Capsule": {"radius": RADIUS, "length": 1}}, "Transform": {"translation": [2, PLATFORM_TOP + STANDS, 0]}}));
    engine.enter(Mode::Paused);
    engine.call(json!({"do": "step", "ticks": 5}));
    let world = engine.0.world_mut();
    let mut bodies = world.query::<(Entity, &avian3d::prelude::RigidBody)>();
    let body = bodies.iter(world).find(|(entity, body)| {
        body.is_kinematic() && !world.entity(*entity).contains::<Character>()
    });
    let body = body.unwrap().0;
    world.entity_mut(body).insert(moves);
    if !moves.by_place {
        world.entity_mut(body).insert((
            avian3d::prelude::LinearVelocity(moves.linear),
            avian3d::prelude::AngularVelocity(Vec3::Y * moves.turns),
        ));
    }
    (World { engine, who }, platform)
}

#[test]
fn it_rides_what_moves_and_turns() {
    let moves = [
        ("sideways", Vec3::X * 3.0, 0.0),
        ("up", Vec3::Y * 2.0, 0.0),
        ("down", Vec3::Y * -0.4, 0.0),
        ("aslant", vec3(2.0, 1.0, -1.0), 0.0),
        ("round", Vec3::ZERO, 1.5),
        ("round and on", Vec3::X, -1.0),
    ];
    for (what, linear, turns) in moves {
        for by_place in [false, true] {
            let (mut world, platform) = on_platform(Moves {
                linear,
                turns,
                by_place,
            });
            let before = world.at(platform);
            for _ in 0..60 {
                world.step(1);
                assert!(world.stands(), "{what} {by_place}");
            }
            // As far as the platform, and round its middle.
            let moved = world.at(platform) - before;
            assert!(moved.distance(linear) < 0.001, "{what}: {moved}");
            let arm = Quat::from_rotation_y(turns) * Vec3::X * 2.0;
            let expected = linear + arm + Vec3::Y * (PLATFORM_TOP + STANDS);
            close(
                world.me(),
                expected.into(),
                0.03,
                &format!("{what} {by_place}"),
            );
            let turned = &world.engine.get(world.who).components["Transform"]["rotation"];
            let turned: Quat = serde_json::from_value(turned.clone()).unwrap();
            assert!(
                turned.angle_between(Quat::from_rotation_y(turns)) < 0.01,
                "{what}"
            );
        }
    }
}

/// A jump takes the platform's motion along, so it lands where it was on it.
#[test]
fn it_jumps_on_a_moving_platform_and_off_it() {
    let linear = Vec3::X * 3.0;
    let (mut world, platform) = on_platform(Moves {
        linear,
        turns: 0.0,
        by_place: false,
    });
    let apart = |world: &mut World| world.me() - world.at(platform);
    world.step(30);
    let before = apart(&mut world);
    world.steer(json!({"jump": true}));
    world.step(20);
    assert!(!world.stands());
    world.step(60);
    assert!(world.stands());
    assert!(before.distance(apart(&mut world)) < 0.1);
}

#[test]
fn it_pushes_what_is_light_and_not_what_is_heavy() {
    // On Avian's friction of 0.5, a force of f moves what is lighter than f / (0.5 * 9.81): 61 kg for 300 N.
    let rows = [
        (300, 30, true),
        (300, 100, false),
        (1000, 100, true),
        (0, 1, false),
    ];
    for (push_force, mass, moves) in rows {
        let what = format!("{push_force} N, {mass} kg");
        let cube = json!({"Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Mass": mass, "Transform": {"translation": [0, 0.5, -2]}});
        let start = [0.0, STANDS, 0.0];
        let mut world = World::with(vec![cube], start, json!({"push_force": push_force}));
        world.step(10);
        world.steer(json!({"go": [0, 1]}));
        world.step(120);
        let (me, cube) = (world.me(), world.at(Id(1)));
        assert!(
            me.z > cube.z + 0.5 + RADIUS - 0.05,
            "{what}: behind it, not in it"
        );
        match moves {
            true => assert!(cube.z < -5.0, "{what}: {cube}"),
            false => close(cube, [0.0, 0.5, -2.0], 0.02, &what),
        }
    }
}

/// Over a floor and along a wall of one mesh, askew to the edges between its triangles.
#[test]
fn it_does_not_catch_on_the_edges_of_triangles() {
    const CELLS: u32 = 64;
    const WIDE: f32 = 0.37;
    let corners = |across: Vec3, up: Vec3, from: Vec3| -> Vec<Vec3> {
        (0..=CELLS)
            .flat_map(|row| (0..=CELLS).map(move |column| (row as f32, column as f32)))
            .map(|(row, column)| from + (across * column + up * row) * WIDE)
            .collect()
    };
    let half = CELLS as f32 * WIDE / 2.0;
    let rows = [
        (
            "floor",
            corners(Vec3::X, Vec3::NEG_Z, vec3(-half, 0.1, half)),
            [3.0, 4.0],
            [0.6, 0.8],
        ),
        (
            "wall",
            corners(Vec3::X, Vec3::Y, vec3(-half, -1.0, -0.5)),
            [3.0, 4.0],
            [0.6, 0.0],
        ),
    ];
    for (what, corners, go, goes) in rows {
        let floor = corners[0].y.max(0.0);
        let mut world = World::new(
            vec![json!({"Name": "Mesh", "RigidBody": "Static"})],
            [0.0, STANDS + floor, 0.0],
        );
        let cell = |at: u32| {
            let (a, up) = (at, at + CELLS + 1);
            [[a, a + 1, up + 1], [a, up + 1, up]]
        };
        let cells =
            (0..CELLS).flat_map(|row| (0..CELLS).map(move |column| row * (CELLS + 1) + column));
        // As a Model's mesh is made solid.
        let flags = TrimeshFlags::FIX_INTERNAL_EDGES;
        let mesh = Collider::trimesh_with_config(corners, cells.flat_map(cell).collect(), flags);
        let engine = world.engine.0.world_mut();
        let mut named = engine.query::<(Entity, &Name)>();
        let (entity, _) = (named.iter(engine))
            .find(|(_, name)| name.as_str() == "Mesh")
            .unwrap();
        engine.entity_mut(entity).insert(mesh);
        world.step(10);
        world.steer(json!({"go": go}));
        world.step(60);
        let mut before = world.me();
        for tick in 0..60 {
            world.step(1);
            let now = world.me();
            let [right, forward] = goes.map(|part| part * 5.0 / 60.0);
            close(
                now - before,
                [right, 0.0, -forward],
                0.001,
                &format!("{what}, tick {tick}"),
            );
            before = now;
        }
    }
}

/// A wall that moves takes it along, and what never moves stops it, whatever pushes.
#[test]
fn nothing_pushes_it_through_a_wall() {
    for speed in [1.0, 5.0, 20.0] {
        let mut world = World::new(
            vec![
                solid([0.1, 4.0, 8.0], [2.0, 2.0, 0.0]),
                json!({"Shape": {"Cuboid": {"size": [1, 3, 6]}}, "Solid": "AsSeen", "RigidBody": "Kinematic", "Transform": {"translation": [-3, 1.6, 0]}}),
            ],
            [0.0, STANDS, 0.0],
        );
        world.step(5);
        let engine = world.engine.0.world_mut();
        let mut bodies = engine.query::<(
            &avian3d::prelude::RigidBody,
            &mut avian3d::prelude::LinearVelocity,
            Has<Character>,
        )>();
        for (body, mut velocity, is_character) in bodies.iter_mut(engine) {
            if body.is_kinematic() && !is_character {
                velocity.0 = Vec3::X * speed;
            }
        }
        for _ in 0..180 {
            world.step(1);
            let me = world.me();
            assert!(me.x < 1.95 - RADIUS + 0.001, "{speed} m/s: {me}");
            assert!(me.y > STANDS - 0.02, "{speed} m/s: {me}");
        }
    }
}

#[test]
fn what_is_solid_on_its_own_model_does_not_push_it() {
    let thigh = json!({"RigidBody": "Kinematic", "Solid": {"Of": {"Capsule": {"radius": 0.1, "length": 0.3}}}, "Transform": {"translation": [0.2, -0.3, 0]}});
    let [with, without] = [true, false].map(|has_thigh| {
        let mut world = World::new(vec![], [0.0, STANDS, 0.0]);
        if has_thigh {
            let spawn = json!({"do": "spawn", "components": thigh, "parent": world.who});
            world.engine.call(spawn);
        }
        world.steer(json!({"go": [0, 1]}));
        world.step(60);
        world.me()
    });
    assert_eq!(with, without);
}

#[test]
fn a_trigger_tells_who_comes_and_goes_and_stops_nobody() {
    for body in [None, Some("Static"), Some("Kinematic")] {
        let mut volume = json!({"Trigger": {"Of": {"Cuboid": {"size": [2, 2, 2]}}}, "Transform": {"translation": [0, 1, -3]}});
        if let Some(body) = body {
            volume["RigidBody"] = json!(body);
        }
        let mut world = World::new(vec![volume], [0.0, STANDS, 0.0]);
        world.step(1);
        world.steer(json!({"go": [0, 1]}));
        let mut inside = Vec::new();
        for _ in 0..100 {
            world.step(1);
            let who = world.who;
            let touching = locus_engine::signal::touching(world.engine.0.world());
            inside.push(touching.contains(&(Id(1), who)));
        }
        // As if it was not there: it is in it from z = -2 + 0.4 to z = -4 - 0.4.
        close(
            world.me(),
            [0.0, STANDS, -(IN_A_SECOND + 40.0 / 12.0)],
            0.01,
            "through it",
        );
        let from = inside.iter().position(|inside| *inside).unwrap();
        let ticks = inside.iter().filter(|inside| **inside).count();
        assert!((20..=25).contains(&from), "{body:?}: {from}");
        assert!((32..=36).contains(&ticks), "{body:?}: {ticks}");
        assert!(
            inside[from..from + ticks].iter().all(|inside| *inside),
            "{body:?}: once"
        );
    }
}

/// A course with steps, a slope, a wall, boxes to push, and a jump.
fn course() -> Vec<Value> {
    let mut course = stairs(0.3, 0.4, 3);
    course.push(solid([0.5, 3.0, 4.0], [3.0, 1.5, -1.0]));
    for index in 0..4 {
        course.push(json!({"Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Transform": {"translation": [-2.0 - 0.3 * f64::from(index), 0.6 + 1.05 * f64::from(index), 1.0]}}));
    }
    course
}

const INPUT: [(u32, &str); 5] = [
    (25, r#"{"go": [-1, -0.3]}"#),
    (35, r#"{"go": [0.4, 1], "jump": true}"#),
    (30, r#"{"go": [1, 0.8], "heading": 20}"#),
    (20, r#"{"go": [1, 0], "crouch": true}"#),
    (40, r#"{"go": [0.2, 1]}"#),
];

#[test]
fn the_same_input_gives_the_same_path() {
    // In a playtest, cut up in several ways.
    let mut paths: Vec<Vec<Shown>> = Vec::new();
    for cut in [1000, 1, 7, 13] {
        let mut world = World::new(course(), [0.0, STANDS, 0.0]);
        for _ in 0..2 {
            for (ticks, steer) in INPUT {
                world.steer(serde_json::from_str(steer).unwrap());
                let mut left = ticks;
                while left > 0 {
                    world.step(left.min(cut));
                    left -= left.min(cut);
                }
            }
            paths.push(world.engine.scene());
            world.engine.call(json!({"do": "stop"}));
            world.engine.enter(Mode::Paused);
        }
    }
    assert!(paths.iter().all(|path| *path == paths[0]));

    // And as it is played, with frames of any length: what it does at a tick is what counts.
    #[derive(Resource, Default)]
    struct Path(Vec<(Vec3, Quat)>);
    let mut played = Vec::new();
    for frames in [
        vec![1.0],
        vec![0.3],
        vec![0.2, 2.6, 0.9],
        vec![3.7, 0.1],
        vec![2.0],
    ] {
        let mut engine = Engine::with(|app| {
            app.init_resource::<Path>()
                .add_systems(
                    FixedUpdate,
                    |mut all: Query<&mut Steer>, path: Res<Path>| {
                        let mut until = 0;
                        let now = INPUT.iter().find(|(ticks, _)| {
                            until += *ticks as usize;
                            path.0.len() < until
                        });
                        for mut steer in &mut all {
                            let input: Value = now.map_or(json!({}), |(_, steer)| {
                                serde_json::from_str(steer).unwrap()
                            });
                            let go = &input["go"];
                            *steer = Steer {
                                go: serde_json::from_value(go.clone()).unwrap_or_default(),
                                heading: input["heading"].as_f64().unwrap_or_default() as f32,
                                jump: input["jump"] == true,
                                crouch: input["crouch"] == true,
                                ..default()
                            };
                        }
                    },
                )
                .add_systems(
                    FixedLast,
                    |all: Query<&Transform, With<Stance>>, mut path: ResMut<Path>| {
                        path.0
                            .extend(all.iter().map(|place| (place.translation, place.rotation)));
                    },
                );
        });
        engine.spawn(json!({"Shape": {"Plane": {"size": [60, 60]}}, "Solid": "AsSeen", "RigidBody": "Static"}));
        for other in course() {
            engine.spawn(other);
        }
        engine.spawn(json!({"Character": {}, "Shape": {"Capsule": {"radius": RADIUS, "length": 1}}, "Transform": {"translation": [0, STANDS, 0]}}));
        engine.ask(command(json!({"do": "play"}))).unwrap();
        for ticks in frames.iter().cycle() {
            let frame = Duration::from_secs_f64(ticks / TICK_HZ);
            engine
                .0
                .insert_resource(TimeUpdateStrategy::ManualDuration(frame));
            engine.0.update();
            if engine.0.world().resource::<Path>().0.len() >= 150 {
                break;
            }
        }
        let mut path = std::mem::take(&mut engine.0.world_mut().resource_mut::<Path>().0);
        path.truncate(150);
        played.push(path);
    }
    for (index, path) in played.iter().enumerate() {
        let other = path
            .iter()
            .zip(&played[0])
            .position(|(one, two)| one != two);
        assert_eq!(
            other.map(|tick| (tick, path[tick], played[0][tick])),
            None,
            "frames {index}"
        );
    }
}

/// All that a character goes on from is in its components: put into another world, they lead to the same path.
#[test]
fn its_state_can_be_taken_elsewhere() {
    let solids = || {
        let mut all = stairs(0.3, 0.4, 3);
        all.push(solid([0.5, 3.0, 4.0], [3.0, 1.5, -1.0]));
        all
    };
    let mut one = World::new(solids(), [0.0, STANDS, 0.0]);
    let mut moments = Vec::new();
    for (ticks, steer) in INPUT {
        one.steer(serde_json::from_str(steer).unwrap());
        one.step(ticks / 2);
        moments.push(one.engine.get(one.who).components);
        one.step(20);
        moments.push(one.engine.get(one.who).components);
    }
    for (index, moment) in moments.chunks(2).enumerate() {
        let mut other = World::new(solids(), [0.0, 9.0, 0.0]);
        let who = other.who;
        // Before its first tick.
        (other.engine).call(json!({"do": "insert", "id": who, "components": moment[0]}));
        other.step(20);
        let there = other.engine.get(who).components;
        for name in ["Transform", "Stance", "Steer"] {
            assert_eq!(there[name], moment[1][name], "moment {index}: {name}");
        }
    }
}

#[test]
fn what_does_not_fit_is_refused() {
    let mut world = World::new(vec![], [0.0, STANDS, 0.0]);
    world.engine.call(json!({"do": "stop"}));
    let rows = [
        (
            json!({"Character": {}, "RigidBody": "Dynamic"}),
            "\"Kinematic\"",
        ),
        (json!({"Character": {"steepest_slope": 90}}), "90 degrees"),
        (json!({"Character": {"speed": -1}}), "below zero"),
        (json!({"Solid": "AsSeen", "Trigger": "AsSeen"}), "Trigger"),
    ];
    for (components, reason) in rows {
        let error = world
            .engine
            .refused(json!({"do": "spawn", "components": components}));
        assert!(error.to_string().contains(reason), "{components}: {error}");
    }
}

/// A world with a camera behind the character, and the actions that turn it.
fn followed(others: Vec<Value>, at: [f32; 3], follow: Value) -> (World, Id, tempfile::TempDir) {
    let project = tempfile::tempdir().unwrap();
    let input =
        json!({"contexts": [{"name": "walking", "actions": [{"name": "look", "kind": "axis2"}]}]});
    std::fs::write(project.path().join("input.json"), input.to_string()).unwrap();
    let mut world = World::new(others, at);
    world.engine.call(json!({"do": "stop"}));
    let directory = locus_engine::script::Project(project.path().into());
    world.engine.0.insert_resource(directory);
    let mut camera = json!({"Camera3d": {}, "Follow": follow, "Orbit": {"pitch": 0}});
    camera["Follow"]["target"] = json!(world.who);
    let camera = world.engine.spawn(camera);
    world.engine.enter(Mode::Paused);
    (world, camera, project)
}

fn look(world: &mut World, turn: [f32; 2]) {
    (world.engine).call(json!({"do": "hold", "actions": {"look": turn}}));
}

#[test]
fn the_camera_turns_about_it_and_looks_at_it() {
    let start = [0.0, STANDS, 0.0];
    let rows = [
        // How much it is turned in 30 ticks, and the yaw and pitch that come of it.
        ([0.0, 0.0], 0.0, 0.0),
        ([3.0, 0.0], -90.0, 0.0),
        ([-1.0, -1.0], 30.0, -30.0),
        ([9.0, 5.0], 90.0, 40.0),
        ([0.0, -5.0], 0.0, -70.0),
    ];
    for (turn, yaw, pitch) in rows {
        let (mut world, camera, _project) = followed(
            // It looks through a Trigger.
            vec![
                json!({"Trigger": "AsSeen", "Shape": {"Cuboid": {"size": [9, 9, 0.2]}}, "Transform": {"translation": [0, 6, 2]}}),
            ],
            start,
            json!({"distance": 4, "height": 5}),
        );
        world.step(5);
        look(&mut world, turn);
        world.step(30);
        look(&mut world, [0.0, 0.0]);
        world.step(5);
        let components = world.engine.get(camera).components;
        let number = |name: &str| components["Orbit"][name].as_f64().unwrap() as f32;
        assert!(
            (number("yaw") - yaw).abs() < 0.01,
            "{turn:?}: {components:?}"
        );
        assert!(
            (number("pitch") - pitch).abs() < 0.01,
            "{turn:?}: {components:?}"
        );
        let place: Transform = Transform {
            translation: world.at(camera),
            rotation: serde_json::from_value(components["Transform"]["rotation"].clone()).unwrap(),
            ..default()
        };
        let seen = place.translation + place.forward() * 4.0;
        close(
            seen,
            [0.0, STANDS + 5.0, 0.0],
            0.01,
            "the point it looks at",
        );

        // Forward is away from the camera.
        world.steer(json!({"go": [0, 1], "heading": yaw}));
        world.step(60);
        let went = world.me().with_y(0.0).normalize();
        assert!(
            went.dot(place.forward().with_y(0.0).normalize()) > 0.9999,
            "{turn:?}: {went}"
        );
    }
}

/// In a room of 5 by 5 by 3 metres it stays in the room, whichever way it is turned and wherever the character runs.
#[test]
fn the_camera_goes_through_no_wall() {
    let room = vec![
        solid([0.2, 3.0, 5.0], [2.6, 1.5, 0.0]),
        solid([0.2, 3.0, 5.0], [-2.6, 1.5, 0.0]),
        solid([5.4, 3.0, 0.2], [0.0, 1.5, 2.6]),
        solid([5.4, 3.0, 0.2], [0.0, 1.5, -2.6]),
        solid([5.4, 0.2, 5.4], [0.0, 3.1, 0.0]),
        // A crate that is about does not matter to it.
        json!({"Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Transform": {"translation": [1.5, 0.5, 1.5]}}),
    ];
    let (mut world, camera, _project) = followed(room, [0.0, STANDS, 0.0], json!({"distance": 6}));
    for (go, turn) in [
        ([0, 1], [4.0, 1.0]),
        ([1, 0], [-7.0, -2.0]),
        ([-1, -1], [2.0, 3.0]),
        ([0, 1], [11.0, -3.0]),
    ] {
        world.steer(json!({"go": go, "jump": true}));
        look(&mut world, turn);
        for _ in 0..90 {
            world.step(1);
            let at = world.at(camera);
            let inside = 2.5 - 0.2 + 0.005;
            assert!(at.x.abs() < inside && at.z.abs() < inside, "{at}");
            assert!(at.y > 0.2 - 0.005 && at.y < 2.8 + 0.005, "{at}");
        }
    }
}

/// Up a step in one tick, it follows in many; and between two ticks it is drawn between them.
#[test]
fn the_camera_moves_smoothly() {
    let (mut world, camera, _project) =
        followed(vec![block(-2.0, 0.3)], [0.0, STANDS, 0.0], json!({}));
    world.step(10);
    world.steer(json!({"go": [0, 1]}));
    let mut before = (world.me().y, world.at(camera).y);
    let mut steepest = (0.0_f32, 0.0_f32);
    for _ in 0..60 {
        world.step(1);
        let now = (world.me().y, world.at(camera).y);
        steepest = (
            steepest.0.max(now.0 - before.0),
            steepest.1.max(now.1 - before.1),
        );
        before = now;
    }
    assert!(steepest.0 > 0.1 && steepest.1 < 0.07, "{steepest:?}");

    world.engine.call(json!({"do": "play"}));
    let frame = Duration::from_secs_f64(0.25 / TICK_HZ);
    world
        .engine
        .0
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame));
    let id = world
        .engine
        .0
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, With<Camera3d>>();
    let mut id = id;
    let mut places = Vec::new();
    for _ in 0..40 {
        world.engine.0.update();
        let engine = world.engine.0.world_mut();
        let cameras = id.iter(engine).filter(|entity| {
            engine
                .get::<locus_engine::follow::Follow>(*entity)
                .is_some()
        });
        let camera = cameras.collect::<Vec<_>>()[0];
        places.push(engine.get::<Transform>(camera).unwrap().translation.z);
    }
    let steps: Vec<f32> = places
        .windows(2)
        .skip(8)
        .map(|pair| pair[0] - pair[1])
        .collect();
    let quarter = 5.0 / 60.0 / 4.0;
    assert!(
        steps.iter().all(|step| (step - quarter).abs() < 0.003),
        "{steps:?}"
    );
}

/// Against a form so large the sweep alone lost the ground for a tick now and then: a ray holds it.
#[test]
fn it_never_loses_the_ground_on_a_floor_kilometres_wide() {
    for from in [[13.0, 2.0, -7.0], [700.0, 2.0, 1100.0]] {
        let floor = solid([5000.0, 1.0, 5000.0], [0.0, 0.5, 0.0]);
        let mut world = World::new(vec![floor], from);
        world.step(30);
        for (tick, steer) in (0..600).zip(
            [[0.6, 0.8], [0.0, 0.0], [-1.0, 0.3]]
                .iter()
                .flat_map(|go| [go; 200]),
        ) {
            if tick % 200 == 0 {
                world.steer(json!({"go": steer}));
            }
            world.step(1);
            assert!(world.stands(), "{from:?}, tick {tick}: {}", world.me());
        }
    }
}
