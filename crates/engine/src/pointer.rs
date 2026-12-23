//! The pointer in the view while editing: a click chooses, a drag looks around, the wheel goes nearer. A press on a handle
//! belongs to the gizmo, and while a game's own camera draws the view all of it belongs to the game.

use std::f32::consts::FRAC_PI_2;

use bevy::input::InputSystems;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use locus_protocol::{CommandError, Id};

use crate::Screen;
use crate::cameras::{self, Eye, eye_in_use};
use crate::gizmo;
use crate::ids::Ids;
use crate::look::{self, Selection};

/// A press that moves further than this, in pixels, is a drag.
const CLICK_SLOP: f32 = 4.0;
const RADIANS_PER_PIXEL: f32 = 0.008;
/// How much of the way to the pivot one notch of the wheel leaves.
const NOTCH: f32 = 0.9;
/// Nearest and farthest from the pivot, in metres.
const DISTANCES: (f32, f32) = (0.2, 2000.0);

/// What the left button is doing.
#[derive(Default)]
enum Press {
    #[default]
    None,
    /// It may still become a click.
    Down {
        at: Vec2,
    },
    Orbiting {
        last: Vec2,
    },
    /// It is the gizmo's or the game's.
    NotOurs,
}

/// What the Eye goes around: the last thing selected or focused.
#[derive(Resource, Default)]
struct Pivot(Vec3);

pub fn plugin(app: &mut App) {
    app.init_resource::<Pivot>()
        .add_systems(PreUpdate, take.after(InputSystems));
}

fn take(world: &mut World, mut press: Local<Press>) {
    let buttons = world.resource::<ButtonInput<MouseButton>>();
    let (pressed, down) = (
        buttons.just_pressed(MouseButton::Left),
        buttons.pressed(MouseButton::Left),
    );
    let notches = world.resource::<AccumulatedMouseScroll>().delta.y;
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let pointer = windows
        .single(world)
        .ok()
        .and_then(Window::physical_cursor_position);
    if eye_in_use(world).is_none() {
        *press = if down { Press::NotOurs } else { Press::None };
        return;
    }
    if let Some(place) = middle(world) {
        world.insert_resource(Pivot(place));
    }
    if notches != 0.0 {
        approach(world, notches);
    }
    let Some(now) = pointer else {
        return;
    };
    *press = match std::mem::take(&mut *press) {
        Press::None if pressed && gizmo::is_under_pointer(world) => Press::NotOurs,
        Press::None if pressed => Press::Down { at: now },
        Press::Down { at } if !down => {
            click(world, at);
            Press::None
        }
        Press::Down { at } if at.distance(now) > CLICK_SLOP => {
            orbit(world, now - at);
            Press::Orbiting { last: now }
        }
        Press::Orbiting { last } if down => {
            orbit(world, now - last);
            Press::Orbiting { last: now }
        }
        Press::Orbiting { .. } | Press::NotOurs if !down => Press::None,
        same => same,
    };
}

fn click(world: &mut World, at: Vec2) {
    let hit = look::pick(world, at).ok().flatten();
    look::select(world, hit.into_iter().collect()).expect("what was hit is there");
}

/// The middle of what is selected.
fn middle(world: &World) -> Option<Vec3> {
    let ids = world.resource::<Ids>();
    let place = |id: &Id| {
        world
            .get::<GlobalTransform>(ids.get(*id)?)
            .map(GlobalTransform::translation)
    };
    let places: Vec<Vec3> = world
        .resource::<Selection>()
        .0
        .iter()
        .filter_map(place)
        .collect();
    (!places.is_empty()).then(|| places.iter().sum::<Vec3>() / places.len() as f32)
}

/// Turns the Eye around the pivot. The pivot need not be in the middle of the view: it stays where it is seen.
fn orbit(world: &mut World, drag: Vec2) {
    let pivot = world.resource::<Pivot>().0;
    let mut eyes = world.query_filtered::<&mut Transform, With<Eye>>();
    let Ok(mut eye) = eyes.single_mut(world) else {
        return;
    };
    let (_, pitch, _) = eye.rotation.to_euler(EulerRot::YXZ);
    let upright = FRAC_PI_2 - 0.01;
    let tilt = (pitch - drag.y * RADIANS_PER_PIXEL).clamp(-upright, upright) - pitch;
    let turn = Quat::from_rotation_y(-drag.x * RADIANS_PER_PIXEL)
        * Quat::from_axis_angle(*eye.right(), tilt);
    eye.rotate_around(pivot, turn);
    eye.rotation = eye.rotation.normalize();
}

/// Moves the Eye, without turning it, to where these entities just fit into the view. While a game's own camera draws the
/// view, that is seen from Stop on.
pub fn focus(world: &mut World, ids: &[Id]) -> Result<(), CommandError> {
    let (min, max) = look::bounds(world, ids)?;
    if matches!(world.resource::<Screen>(), Screen::Headless | Screen::NoGpu) {
        return Err(CommandError::NoView(
            "without an editor or a window there is no view to turn; screenshot and look take a place to look from".into(),
        ));
    }
    let (middle, radius) = (min.midpoint(max), min.distance(max) / 2.0);
    let size = cameras::view_size(world);
    let mut eyes = world.query_filtered::<(&mut Transform, &Projection), With<Eye>>();
    if let Ok((mut eye, Projection::Perspective(optics))) = eyes.single_mut(world) {
        let up = optics.fov / 2.0;
        let across = (up.tan() * size.x / size.y).atan();
        let distance = (radius / up.min(across).sin()).clamp(DISTANCES.0, DISTANCES.1);
        eye.translation = middle - eye.forward() * distance;
    }
    world.insert_resource(Pivot(middle));
    Ok(())
}

fn approach(world: &mut World, notches: f32) {
    let pivot = world.resource::<Pivot>().0;
    let mut eyes = world.query_filtered::<&mut Transform, With<Eye>>();
    let Ok(mut eye) = eyes.single_mut(world) else {
        return;
    };
    let distance = eye.translation.distance(pivot).max(DISTANCES.0);
    let step = distance - (distance * NOTCH.powf(notches)).clamp(DISTANCES.0, DISTANCES.1);
    let forward = eye.forward();
    eye.translation += forward * step;
}
