//! The pointer caught in the engine's own window, so that it never gets to an edge while a camera turns by it: from a click
//! until Escape, until the window loses the focus, or until no such camera is seen, as when the game pauses, ends, opens a
//! menu or turns its context off.

use bevy::input::InputSystems;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use locus_protocol::Mode;

use crate::follow::Follow;
use crate::mode::Game;
use crate::{Screen, action, cameras, execute, input, interface};

pub fn plugin(app: &mut App) {
    // Before the ticks get the click.
    app.add_systems(
        PreUpdate,
        catch
            .after(InputSystems)
            .before(execute::work)
            .run_if(resource_equals(Screen::Window)),
    );
}

/// Whether the camera that is seen turns by the pointer now.
fn turns(world: &mut World) -> bool {
    if world.resource::<Game>().mode() != Mode::Playing || interface::takes_input(world) {
        return false;
    }
    let camera = cameras::scene_camera(world);
    let follow = camera.and_then(|camera| world.get::<Follow>(camera));
    follow.is_some_and(|follow| action::is_by_pointer(world, &follow.turned_by))
}

fn catch(world: &mut World) {
    let turns = turns(world);
    let escapes = (world.resource::<ButtonInput<KeyCode>>()).just_pressed(KeyCode::Escape);
    let clicks = (world.resource::<ButtonInput<MouseButton>>())
        .any_just_pressed(input::BUTTONS.map(|(_, button)| button));
    let mut windows = world.query_filtered::<(&Window, &mut CursorOptions), With<PrimaryWindow>>();
    let Ok((window, mut cursor)) = windows.single_mut(world) else {
        return;
    };
    let was = cursor.grab_mode != CursorGrabMode::None;
    let is = turns && window.focused && !escapes && (was || clicks);
    if was == is {
        return;
    }
    cursor.grab_mode = match is {
        true => CursorGrabMode::Locked,
        false => CursorGrabMode::None,
    };
    cursor.visible = !is;
    if is {
        // This click was for the window, and is no blow in the game.
        world.resource_mut::<Messages<MouseButtonInput>>().clear();
    }
}
