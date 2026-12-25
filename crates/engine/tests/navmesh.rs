//! Where walkers can go: made from what is solid and stays, by the size of the walker, with areas, links and the change of
//! the world; and in a game the same to the tick, whatever was done before it.

mod common;

use bevy::prelude::*;
use common::Engine;
use locus_protocol::{Id, Mode, Navmesh, Path, Reply};
use serde_json::{Value, json};

fn cuboid(size: [f32; 3], at: [f32; 3]) -> Value {
    json!({"Shape": {"Cuboid": {"size": size}}, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"translation": at}})
}

/// A floor of 20 by 20 metres at height 0, a wall over most of its middle that leaves 4 m free on the right, and a navmesh.
fn hall() -> (Engine, Id, Id) {
    let mut engine = Engine::new();
    engine.call(json!({"do": "new_scene"}));
    engine.spawn(cuboid([20.0, 1.0, 20.0], [0.0, -0.5, 0.0]));
    let wall = engine.spawn(cuboid([16.0, 3.0, 1.0], [-2.0, 1.5, 0.0]));
    let mesh = engine.spawn(json!({"Navmesh": {"size": [24, 10, 24]}}));
    (engine, wall, mesh)
}

const BEHIND: [f32; 3] = [-6.0, 0.0, -4.0];
const BEFORE: [f32; 3] = [-6.0, 0.0, 4.0];

fn path(engine: &mut Engine, from: [f32; 3], to: [f32; 3]) -> Path {
    match engine.call(json!({"do": "path", "from": from, "to": to})) {
        Reply::Path(path) => path,
        other => panic!("{other:?}"),
    }
}

fn listed(engine: &mut Engine) -> Vec<Navmesh> {
    match engine.call(json!({"do": "navmeshes"})) {
        Reply::Navmeshes(all) => all,
        other => panic!("{other:?}"),
    }
}

fn near(value: f32, expected: f32, within: f32, what: &str) {
    assert!(
        (value - expected).abs() <= within,
        "{what}: {value}, not {expected}"
    );
}

#[test]
fn a_way_goes_around_a_wall_and_follows_every_edit() {
    let (mut engine, wall, mesh) = hall();
    let around = path(&mut engine, BEHIND, BEFORE);
    assert!(around.arrives);
    // To the end of the wall at 6 and the radius beyond it, and back.
    let turn = around
        .points
        .iter()
        .map(|at| at.point[0])
        .fold(f32::MIN, f32::max);
    near(turn, 6.4, 0.3, "it turns beside the wall");
    near(around.metres, 27.4, 0.5, "its length");

    let all = listed(&mut engine);
    assert_eq!((all.len(), all[0].id, &all[0].error), (1, mesh, &None));
    // The floor without what is nearer to its edge than the radius, and without the wall and the ground beside it. Nothing
    // inside or on top of the wall but a strip that is too narrow.
    near(all[0].area, 19.2 * 19.2 - 16.0 * 2.0, 8.0, "ground");

    engine.call(json!({"do": "set", "id": wall, "component": "Transform", "path": "translation.y", "value": 20}));
    near(
        path(&mut engine, BEHIND, BEFORE).metres,
        8.0,
        0.1,
        "without the wall",
    );
    engine.call(json!({"do": "undo"}));
    assert_eq!(path(&mut engine, BEHIND, BEFORE).metres, around.metres);
    engine.call(
        json!({"do": "set", "id": wall, "component": "RigidBody", "path": "", "value": "Dynamic"}),
    );
    near(
        path(&mut engine, BEHIND, BEFORE).metres,
        8.0,
        0.1,
        "what moves is no wall",
    );
    engine.call(json!({"do": "undo"}));
    engine.call(json!({"do": "despawn", "id": wall}));
    near(
        path(&mut engine, BEHIND, BEFORE).metres,
        8.0,
        0.1,
        "deleted",
    );
    engine.call(json!({"do": "despawn", "id": mesh}));
    assert_eq!(listed(&mut engine), []);
    engine.refused(json!({"do": "path", "from": BEHIND, "to": BEFORE}));
}

#[test]
fn it_depends_on_the_size_of_the_walker() {
    // The gap beside the wall is as wide as `gap`, under a beam at 2.2 m, behind a kerb of 0.3 m.
    let rows = [
        (json!({}), true),
        (json!({"radius": 1.0}), false),
        (json!({"height": 2.4}), false),
        (json!({"step_height": 0.1}), false),
        (
            json!({"radius": 0.6, "height": 1.7, "step_height": 0.4}),
            true,
        ),
    ];
    for (walker, fits) in rows {
        let (mut engine, _, mesh) = hall();
        engine.spawn(cuboid([2.4, 3.0, 1.0], [8.8, 1.5, 0.0]));
        engine.spawn(cuboid([4.0, 1.0, 1.0], [8.0, 2.7, 0.0]));
        engine.spawn(cuboid([4.0, 0.3, 1.0], [8.0, 0.15, 0.0]));
        for (field, value) in walker.as_object().unwrap() {
            engine.call(json!({"do": "set", "id": mesh, "component": "Navmesh", "path": field, "value": value}));
        }
        let way = path(&mut engine, BEHIND, BEFORE);
        assert_eq!(way.arrives, fits, "{walker}: {way:?}");
    }
}

#[test]
fn stairs_join_where_no_step_is_above_the_step_height() {
    // The rise of each step, and the step_height and cell of the walker.
    let rows = [
        (0.18, 0.25, 0.2, true),
        (0.18, 0.2, 0.2, true),
        (0.18, 0.45, 0.2, true),
        (0.24, 0.25, 0.2, true),
        (0.18, 0.1, 0.2, false),
        (0.4, 0.25, 0.2, false),
    ];
    for (rise, step_height, cell, fits) in rows {
        let mut engine = Engine::new();
        engine.call(json!({"do": "new_scene"}));
        engine.spawn(cuboid([10.0, 1.0, 10.0], [0.0, -0.5, 0.0]));
        // Ten steps of 0.3 m, and a floor on top of them.
        for number in 1..=10 {
            let (height, z) = (rise * number as f32, -0.3 * number as f32);
            engine.spawn(cuboid([3.0, height, 0.3], [0.0, height / 2.0, z]));
        }
        let top = rise * 10.0;
        engine.spawn(cuboid([3.0, top, 3.0], [0.0, top / 2.0, -4.65]));
        engine.spawn(
            json!({"Navmesh": {"size": [12, 10, 12], "step_height": step_height, "cell": cell}}),
        );
        let way = path(&mut engine, [0.0, 0.0, 3.0], [0.0, top, -5.0]);
        assert_eq!(way.arrives, fits, "{rise} {step_height} {cell}: {way:?}");
    }
}

#[test]
fn slopes_and_all_forms_count() {
    let turned = |degrees: f32| Quat::from_rotation_z(degrees.to_radians()).to_array();
    let form = |shape: Value, rotation: [f32; 4]| json!({"Shape": shape, "Solid": "AsSeen", "RigidBody": "Static", "Transform": {"rotation": rotation}});
    let slab = json!({"Cuboid": {"size": [10, 0.2, 10]}});
    let rows = [
        (form(slab.clone(), turned(30.0)), 52.0, 95.0),
        (form(slab, turned(60.0)), 0.0, 0.0),
        (
            form(json!({"Plane": {"size": [10, 10]}}), turned(0.0)),
            80.0,
            90.0,
        ),
        (
            form(json!({"Cylinder": {"radius": 5, "height": 4}}), turned(0.0)),
            58.0,
            70.0,
        ),
        (
            json!({"Terrain": {"size": [10, 10], "height": 5}, "Solid": "AsSeen", "RigidBody": "Static"}),
            75.0,
            90.0,
        ),
        // Up to 45 degrees.
        (
            form(json!({"Sphere": {"radius": 5}}), turned(0.0)),
            25.0,
            42.0,
        ),
        (
            form(json!({"Capsule": {"radius": 5, "length": 4}}), turned(0.0)),
            25.0,
            42.0,
        ),
    ];
    for (what, least, most) in rows {
        let mut engine = Engine::new();
        engine.call(json!({"do": "new_scene"}));
        engine.spawn(json!({"Navmesh": {"size": [24, 24, 24]}}));
        engine.spawn(what.clone());
        let area = listed(&mut engine)[0].area;
        assert!((least..=most).contains(&area), "{area} m² on {what}");
    }
}

#[test]
fn areas_cost_more_or_are_closed() {
    // Through the box it is 8 m, around it about 11.
    let rows = [
        (json!({"cost": 1}), true),
        (json!({"cost": 1.2}), true),
        (json!({"cost": 8}), false),
        (json!({"closed": true}), false),
    ];
    for (area, through) in rows {
        let (mut engine, wall, _) = hall();
        engine.call(json!({"do": "despawn", "id": wall}));
        let mut box_ = area.clone();
        box_["size"] = json!([8, 2, 3]);
        let id = engine.spawn(json!({"NavArea": box_, "Transform": {"translation": [-6, 0, 0]}}));
        let way = path(&mut engine, BEHIND, BEFORE);
        assert!(way.arrives);
        assert_eq!(way.metres < 8.1, through, "{area}: {way:?}");
        engine.call(json!({"do": "despawn", "id": id}));
        near(
            path(&mut engine, BEHIND, BEFORE).metres,
            8.0,
            0.1,
            "without it",
        );
    }
}

#[test]
fn links_join_what_no_ground_does() {
    let (mut engine, wall, _) = hall();
    engine.call(json!({"do": "insert", "id": wall, "components": {"Shape": {"Cuboid": {"size": [40, 3, 1]}}}}));
    let closed = path(&mut engine, BEHIND, BEFORE);
    assert!(!closed.arrives);
    let end = closed.points.last().unwrap().point;
    near(end[2], -0.9, 0.3, "it goes as near as it can");

    let link = |both: bool| json!({"NavLink": {"to": [0, 0, 3], "both_ways": both}, "Transform": {"translation": [3, 0, -1.5]}});
    let id = engine.spawn(link(false));
    let there = path(&mut engine, BEHIND, BEFORE);
    assert!(there.arrives);
    let over: Vec<Option<Id>> = there.points.iter().map(|point| point.link).collect();
    assert_eq!(over, [None, Some(id), None, None], "{there:?}");
    assert!(!path(&mut engine, BEFORE, BEHIND).arrives, "one way");
    engine.call(
        json!({"do": "set", "id": id, "component": "NavLink", "path": "both_ways", "value": true}),
    );
    assert!(path(&mut engine, BEFORE, BEHIND).arrives, "both ways");
    engine.call(
        json!({"do": "set", "id": id, "component": "NavLink", "path": "open", "value": false}),
    );
    assert!(!path(&mut engine, BEFORE, BEHIND).arrives, "closed");

    assert_eq!(listed(&mut engine)[0].links[0].error, None);
    engine.call(
        json!({"do": "set", "id": id, "component": "NavLink", "path": "to", "value": [0, 5, 3]}),
    );
    let error = listed(&mut engine)[0].links[0].error.clone().unwrap();
    assert!(error.contains("of to"), "{error}");
}

/// What a game makes of a wall that sinks at its 10th tick: how long the way is after each.
fn play(engine: &mut Engine, wall: Id) -> Vec<Path> {
    engine.enter(Mode::Paused);
    let mut ways = Vec::new();
    for tick in 0..40 {
        if tick == 10 {
            engine.call(json!({"do": "set", "id": wall, "component": "Transform", "path": "translation.y", "value": -9}));
        }
        engine.call(json!({"do": "step", "ticks": 1}));
        ways.push(path(engine, BEHIND, BEFORE));
    }
    engine.call(json!({"do": "stop"}));
    ways
}

#[test]
fn a_game_repeats_to_the_tick() {
    let (mut engine, wall, _) = hall();
    let first = play(&mut engine, wall);
    let changes = first.windows(2).filter(|two| two[0] != two[1]).count();
    assert_eq!(changes, 1, "it changes once");
    let when = first.iter().position(|way| way.metres < 9.0).unwrap();
    assert_eq!(when, 16, "a fixed time after the change");
    assert_eq!(play(&mut engine, wall), first, "again");

    // The tiles were made anew in another order.
    for x in [5.0, -9.0, 0.0, -2.0] {
        engine.call(json!({"do": "set", "id": wall, "component": "Transform", "path": "translation.x", "value": x}));
        path(&mut engine, BEHIND, BEHIND);
    }
    assert_eq!(play(&mut engine, wall), first, "after edits");
}

#[test]
fn what_no_navmesh_can_be_is_refused() {
    let mut engine = Engine::new();
    let refused = [
        json!({"Navmesh": {"size": [0, 1, 1]}}),
        json!({"Navmesh": {"cell": 0}}),
        json!({"Navmesh": {"size": [9000, 10, 9000]}}),
        json!({"Navmesh": {"size": [10, 9000, 10]}}),
        json!({"Navmesh": {"steepest_slope": 90}}),
        json!({"NavArea": {"cost": 0.5}}),
        json!({"NavLink": {"to": [0, 0, 0]}}),
        json!({"NavLink": {"width": 0}}),
    ];
    for components in refused {
        engine.refused(json!({"do": "spawn", "components": components}));
    }
}

fn put(engine: &mut Engine, parent: Id, components: Value) -> Id {
    match engine.call(json!({"do": "spawn", "parent": parent, "components": components})) {
        Reply::Spawned(id) => id,
        other => panic!("{other:?}"),
    }
}

/// A strip of ground in three cells of 64 m with a wall in the first, an area in the second and a gap with a link over it at
/// 38 m, and the camera that decides what is there. All of it from `middle` on.
fn strip(middle: f32) -> (Engine, Id, Id) {
    let mut engine = Engine::new();
    engine.call(json!({"do": "new_scene"}));
    let camera =
        engine.spawn(json!({"Camera3d": {}, "Transform": {"translation": [middle, 9, 0]}}));
    let cells = engine.spawn(json!({"Cells": {"size": 64, "reach": 30}}));
    engine.spawn(json!({"Navmesh": {"size": [200, 20, 30]}, "Transform": {"translation": [middle + 48.25, 0, 0]}}));
    let rows = [
        cuboid([67.0, 1.0, 20.0], [middle + 3.5, -0.5, 0.0]),
        cuboid([60.0, 1.0, 20.0], [middle + 69.0, -0.5, 0.0]),
        cuboid([1.0, 3.0, 16.1], [middle + 7.0, 1.5, 3.0]),
        json!({"NavArea": {"size": [3, 2, 14], "closed": true}, "Transform": {"translation": [middle + 60.0, 0, 4]}}),
        json!({"NavLink": {"to": [4, 0, 0]}, "Transform": {"translation": [middle + 36.0, 0, 1]}}),
    ];
    for row in rows {
        put(&mut engine, cells, row);
    }
    (engine, camera, cells)
}

const KM100: f32 = 102_400.0;

#[test]
fn a_way_through_cells_far_from_the_middle_is_as_one_there() {
    let run = |middle: f32| {
        let (mut engine, camera, _) = strip(middle);
        let ends = [[middle, 0.0, 5.0], [middle + 80.0, 0.0, 7.0]];
        let play = |engine: &mut Engine| {
            engine.enter(Mode::Paused);
            engine.call(json!({"do": "step", "ticks": 3}));
            let mut ways = vec![path(engine, ends[0], [middle + 30.0, 0.0, 5.0])];
            engine.refused(json!({"do": "path", "from": ends[0], "to": ends[1]}));
            engine.call(json!({"do": "set", "id": camera, "component": "Transform", "path": "translation.x", "value": middle + 32.0}));
            let mut when = None;
            for tick in 0..20 {
                engine.call(json!({"do": "step", "ticks": 1}));
                let ask = json!({"do": "path", "from": ends[0], "to": ends[1]});
                if let Ok(Reply::Path(way)) = engine.ask(common::command(ask)) {
                    when = when.or(Some(tick));
                    ways.push(way);
                }
            }
            engine.call(json!({"do": "stop"}));
            (when, ways)
        };
        let first = play(&mut engine);
        assert_eq!(play(&mut engine), first, "it repeats");
        first
    };
    let near = run(0.0);
    let far = run(KM100);
    assert!(near.1.iter().all(|way| way.arrives), "{near:?}");
    let last = near.1.last().unwrap();
    assert!(last.points.iter().any(|point| point.link.is_some()));
    assert!(last.metres > 86.0, "around the wall and the area: {last:?}");
    let numbers = |(when, ways): &(Option<u32>, Vec<Path>), middle: f32| {
        let row = |way: &Path| {
            let points = way
                .points
                .iter()
                .map(|at| [at.point[0] - middle, at.point[1], at.point[2]]);
            (way.metres, way.arrives, points.collect::<Vec<_>>())
        };
        (*when, ways.iter().map(row).collect::<Vec<_>>())
    };
    let (near, far) = (numbers(&near, 0.0), numbers(&far, KM100));
    assert_eq!(near.0, far.0, "in the same tick");
    for (near, far) in near.1.iter().zip(&far.1) {
        assert_eq!((near.0, near.1), (far.0, far.1), "to the last digit");
        for (near, far) in near.2.iter().zip(&far.2) {
            // 32 bits hold no more of a place in the world.
            assert!(Vec3::from(*near).distance(Vec3::from(*far)) < 0.01);
        }
    }
}

#[test]
fn the_zero_that_moves_makes_no_tile_anew() {
    let (mut engine, ..) = hall();
    engine.spawn(cuboid([0.7, 2.0, 0.7], [1.234_567, 1.0, 5.432_1]));
    engine.spawn(
        json!({"NavArea": {"size": [1, 1, 1]}, "Transform": {"translation": [0.1, 0.0, 7.3]}}),
    );
    engine.spawn(json!({"NavLink": {}, "Transform": {"translation": [3.3, 0.0, 1.7]}}));
    let versions = |engine: &mut Engine| {
        listed(engine);
        let all = engine.0.world().resource::<locus_engine::nav::Navmeshes>();
        let made = all.all.values().next().unwrap();
        (
            made.versions.clone(),
            made.offset(engine.0.world().resource()),
        )
    };
    let way = path(&mut engine, BEHIND, BEFORE);
    let (first, _) = versions(&mut engine);
    for x in [0.0, 5000.0, 99_999.0, 0.0] {
        engine.call(json!({"do": "look", "from": {"eye": [x, 5, 0], "at": [x, 0, 0]}}));
        let (now, offset) = versions(&mut engine);
        assert_eq!(now, first, "from {x}");
        assert_eq!(offset.x.abs() < 2048.0, x < 2048.0, "it did move: {offset}");
        // The question brings nobody anywhere, so it is answered from afar.
        let now = path(&mut engine, BEHIND, BEFORE);
        assert_eq!(now.metres, way.metres);
    }
}
