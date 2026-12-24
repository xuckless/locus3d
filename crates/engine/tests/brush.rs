//! The person's brush: a drag over a terrain shapes it, and is one undo step.

mod common;

use std::sync::{Arc, Barrier, Mutex, MutexGuard};

use bevy::input::ButtonState;
use bevy::prelude::KeyCode;
use bevy::tasks::AsyncComputeTaskPool;
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::Reply;
use serde_json::json;

/// How high the ground is at a place along X.
fn height(engine: &mut Engine, x: f32) -> f32 {
    match engine.call(json!({"do": "cast", "from": [x, 100, 0], "direction": [0, -1, 0]})) {
        Reply::Hit(Some(hit)) => hit.point[1],
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_stroke_shapes_the_ground_and_is_one_step() {
    let project = tempfile::tempdir().unwrap();
    let mut engine = Engine::with_view();
    (engine.0).insert_resource(Project(project.path().into()));
    engine.spawn(json!({"Terrain": {"size": [64, 64], "height": 20}}));
    // What is in the middle of the view, a little down, is the terrain. The eye looks along -Z from above.
    let stroke = |engine: &mut Engine, from: f32, to: f32| {
        engine.point(from, 500.0);
        engine.button(ButtonState::Pressed);
        for step in 1..=20 {
            engine.motion((to - from) / 20.0, 0.0);
            engine.point(from + (to - from) * step as f32 / 20.0, 500.0);
        }
        engine.button(ButtonState::Released);
    };
    // It waits until the ground is there.
    assert_eq!(height(&mut engine, 0.0), 0.0);
    let eye = engine.eye();
    engine.call(json!({"do": "use_brush", "brush": "raise", "radius": 30, "strength": 6}));
    stroke(&mut engine, 600.0, 680.0);
    let raised = height(&mut engine, 0.0);
    assert!((0.5..10.0).contains(&raised), "{raised}");
    assert_eq!(engine.eye(), eye, "it is no orbit");

    let status = engine.status();
    engine.call(json!({"do": "use_brush", "brush": {"flatten": {}}, "radius": 30, "strength": 1}));
    stroke(&mut engine, 600.0, 680.0);
    assert_ne!(engine.status().revision, status.revision);
    engine.call(json!({"do": "undo"}));
    assert_eq!(height(&mut engine, 0.0), raised);
    engine.call(json!({"do": "undo"}));
    assert_eq!(height(&mut engine, 0.0), 0.0);

    // Nor does Alt let the brush at the ground.
    engine.key(KeyCode::AltLeft, ButtonState::Pressed);
    stroke(&mut engine, 600.0, 680.0);
    engine.key(KeyCode::AltLeft, ButtonState::Released);
    assert_eq!(height(&mut engine, 0.0), 0.0);
    let turned = engine.eye();
    assert_ne!(turned, eye);

    // Without the tool a drag turns the view, and the ground stays.
    engine.call(json!({"do": "use_tool", "tool": "select"}));
    stroke(&mut engine, 600.0, 680.0);
    assert_eq!(height(&mut engine, 0.0), 0.0);
    assert_ne!(engine.eye(), turned);
}

/// Keeps whatever is to be done beside the game from being begun, until what it returns is dropped.
fn hold_up(gate: &Arc<Mutex<()>>) -> MutexGuard<'_, ()> {
    let closed = gate.lock().unwrap();
    let pool = AsyncComputeTaskPool::get();
    let all = Arc::new(Barrier::new(pool.thread_num() + 1));
    for _ in 0..pool.thread_num() {
        let (gate, all) = (gate.clone(), all.clone());
        let stand = async move {
            all.wait();
            drop(gate.lock());
        };
        pool.spawn(stand).detach();
    }
    all.wait();
    closed
}

/// Also when the hand is done before the ground can follow: the first stroke gives it a picture, which has to be read.
#[test]
fn an_even_drag_leaves_an_even_ridge_however_fast_it_is() {
    for pixels in [10.0, 60.0, 300.0] {
        let project = tempfile::tempdir().unwrap();
        let mut engine = Engine::with_view();
        (engine.0).insert_resource(Project(project.path().into()));
        engine.spawn(json!({"Terrain": {"size": [16, 16], "height": 20}}));
        assert_eq!(height(&mut engine, 0.0), 0.0);
        // As much ground is raised by each drag, and little, so that the view meets it where it was flat.
        let strength = pixels / 100.0;
        engine
            .call(json!({"do": "use_brush", "brush": "raise", "radius": 1, "strength": strength}));
        let mut stroke = || {
            // Of the ground at Z = 0.
            let row = 360.0;
            engine.point(40.0, row);
            engine.button(ButtonState::Pressed);
            for step in 1..=(1200.0 / pixels) as u32 {
                engine.point(40.0 + step as f32 * pixels, row);
            }
            engine.button(ButtonState::Released);
        };
        let gate = Arc::new(Mutex::new(()));
        let closed = hold_up(&gate);
        stroke();
        // Another one in the meantime is a step of its own.
        stroke();
        drop(closed);
        engine.call(json!({"do": "undo"}));
        let ridge: Vec<f32> = (-12..=12)
            .map(|x| height(&mut engine, x as f32 / 4.0))
            .collect();
        let (low, high) = (ridge.iter()).fold((f32::MAX, 0.0_f32), |(low, high), height| {
            (low.min(*height), high.max(*height))
        });
        assert!(low > 0.9 * high && high > 0.005, "{pixels}: {ridge:?}");
        engine.call(json!({"do": "undo"}));
        assert_eq!(height(&mut engine, 0.0), 0.0, "{pixels}");
        engine.call(json!({"do": "redo"}));
        assert_eq!(height(&mut engine, 0.0), ridge[12], "{pixels}");
    }
}
