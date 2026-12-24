//! The pointer in the view while editing. While a game runs, all input belongs to the game and none of this happens.
//!
//! | Input | What it does |
//! |---|---|
//! | left click | chooses what is there, of a model first the whole |
//! | left drag on a handle | the gizmo's |
//! | left drag on a joint, with the tool for it | bends the limb |
//! | left drag on a terrain, with the tool for it | the brush's |
//! | left drag, or with Alt over such a terrain too | orbits the selection, or what was last looked at |
//! | Shift and left drag, or middle drag | pans |
//! | right button | flies: the pointer turns, W A S D go, Q goes down and E up |
//! | wheel | zooms towards what is under the pointer |

use std::f32::consts::FRAC_PI_2;

use bevy::input::InputSystems;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::PrimaryWindow;
use locus_protocol::{CommandError, Id, Mode};

use crate::Screen;
use crate::animation::posing::Pull;
use crate::brush::Sweep;
use crate::cameras::{self, Eye, eye_in_use};
use crate::gizmo;
use crate::ids::Ids;
use crate::instance::Inner;
use crate::look::{self, Selection};
use crate::mode::Game;
use crate::{execute, interface, shots};

/// A press that moves further than this, in pixels, is a drag.
const CLICK_SLOP: f32 = 4.0;
const RADIANS_PER_PIXEL: f32 = 0.008;
/// How much of the way one notch of the wheel leaves.
const NOTCH: f32 = 0.9;
/// Nearest and farthest from what is looked at, in metres.
const DISTANCES: (f32, f32) = (0.2, 2000.0);

/// How a drag moves the Eye.
#[derive(Clone, Copy)]
enum Way {
    Orbit,
    Pan,
    Fly,
}

/// The button, whether Shift must be down with it, and what a drag then does. The first row that fits counts.
const WAYS: [(MouseButton, bool, Way); 4] = [
    (MouseButton::Left, true, Way::Pan),
    (MouseButton::Left, false, Way::Orbit),
    (MouseButton::Middle, false, Way::Pan),
    (MouseButton::Right, false, Way::Fly),
];

/// Where a key goes while flying, as the Eye sees it.
const FLIGHT: [(KeyCode, Vec3); 6] = [
    (KeyCode::KeyW, Vec3::NEG_Z),
    (KeyCode::KeyS, Vec3::Z),
    (KeyCode::KeyA, Vec3::NEG_X),
    (KeyCode::KeyD, Vec3::X),
    (KeyCode::KeyQ, Vec3::NEG_Y),
    (KeyCode::KeyE, Vec3::Y),
];

/// What the hand is doing.
#[derive(Clone, Copy, Default)]
enum Hand {
    #[default]
    Free,
    /// The left button is down. It may still become a click.
    Down {
        at: Vec2,
        moved: Vec2,
        way: Way,
    },
    Dragging {
        button: MouseButton,
        way: Way,
        /// From the Eye to the pivot at the start, which is also how far a second of flight goes.
        reach: f32,
    },
    Sculpting(Sweep),
    Posing(Pull),
    /// What is down is the gizmo's or the game's.
    NotOurs,
}

/// What the Eye goes around: what is selected, else what was last looked at.
#[derive(Resource, Default)]
struct Pivot(Vec3);

pub fn plugin(app: &mut App) {
    app.init_resource::<Pivot>().add_systems(
        PreUpdate,
        (take, shots::go_along)
            .chain()
            .after(InputSystems)
            .before(execute::work),
    );
}

fn take(world: &mut World, mut hand: Local<Hand>) {
    let buttons = world.resource::<ButtonInput<MouseButton>>().clone();
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let motion = world.resource::<AccumulatedMouseMotion>().delta;
    let notches = world.resource::<AccumulatedMouseScroll>().delta.y;
    let any_down = buttons.get_pressed().next().is_some();
    if world.resource::<Game>().mode() != Mode::Edit || eye_in_use(world).is_none() {
        *hand = if any_down { Hand::NotOurs } else { Hand::Free };
        return;
    }
    if let Some(place) = middle(world) {
        world.insert_resource(Pivot(place));
    }
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let window = windows.single(world).ok();
    let pointer = window.and_then(Window::physical_cursor_position);
    if let Some(at) = pointer
        && notches != 0.0
    {
        zoom(world, at, notches);
    }
    let begun = WAYS
        .into_iter()
        .find(|(button, with_shift, _)| buttons.just_pressed(*button) && (shift || !with_shift));
    let sweep = match (*hand, begun, pointer) {
        (Hand::Free, Some((MouseButton::Left, false, _)), Some(at)) if !alt => {
            Sweep::begin(world, at)
        }
        _ => None,
    };
    *hand = match (*hand, begun, pointer) {
        (Hand::Free, ..) if let Some(sweep) = sweep => {
            (sweep.go_on(world, pointer)).map_or(Hand::NotOurs, Hand::Sculpting)
        }
        (Hand::Sculpting(_), ..) if !buttons.pressed(MouseButton::Left) => Hand::Free,
        (Hand::Sculpting(sweep), ..) => {
            (sweep.go_on(world, pointer)).map_or(Hand::NotOurs, Hand::Sculpting)
        }
        (Hand::Free, Some((MouseButton::Left, ..)), _) if gizmo::is_under_pointer(world) => {
            Hand::NotOurs
        }
        (Hand::Posing(_), ..) if !buttons.pressed(MouseButton::Left) => Hand::Free,
        (Hand::Posing(pull), ..) => Hand::Posing(pull.go_on(world)),
        (Hand::Free, Some((MouseButton::Left, _, way)), Some(at)) => {
            match Pull::begin(world, at).filter(|_| !alt) {
                Some(pull) => Hand::Posing(pull),
                None => Hand::Down {
                    at,
                    moved: Vec2::ZERO,
                    way,
                },
            }
        }
        (Hand::Free, Some((button, _, way)), Some(_)) => Hand::Dragging {
            button,
            way,
            reach: reach(world),
        },
        (Hand::Down { at, .. }, ..) if !buttons.pressed(MouseButton::Left) => {
            click(world, at);
            Hand::Free
        }
        (Hand::Down { at, moved, way }, ..) => {
            let moved = moved + motion;
            if moved.length() > CLICK_SLOP {
                let reach = reach(world);
                drag(world, way, reach, moved);
                Hand::Dragging {
                    button: MouseButton::Left,
                    way,
                    reach,
                }
            } else {
                Hand::Down { at, moved, way }
            }
        }
        (Hand::Dragging { button, .. }, ..) if !buttons.pressed(button) => Hand::Free,
        (dragging @ Hand::Dragging { way, reach, .. }, ..) => {
            drag(world, way, reach, motion);
            dragging
        }
        (Hand::NotOurs, ..) if !any_down => Hand::Free,
        (same, ..) => same,
    };
}

fn click(world: &mut World, at: Vec2) {
    // The interface lies over the world.
    let hit = interface::pick(world, at).or_else(|| {
        let hit = look::pick(world, at).ok().flatten();
        let hit = hit.and_then(|picked| picked.id);
        hit.map(|id| meant(world, id))
    });
    look::select(world, hit.into_iter().collect()).expect("what was hit is there");
}

/// A click on a model means the whole of it, until that or a part of it is chosen: then the part.
fn meant(world: &World, hit: Id) -> Id {
    let model = |id: Id| {
        let entity = world.resource::<Ids>().get(id)?;
        world.get::<Inner>(entity)?.node?.model
    };
    let chosen = &world.resource::<Selection>().0;
    let of = model(hit);
    let is_open = (chosen.iter()).any(|id| of == Some(*id) || of == model(*id));
    of.filter(|_| !is_open).unwrap_or(hit)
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

/// From the Eye to the pivot.
fn reach(world: &mut World) -> f32 {
    let pivot = world.resource::<Pivot>().0;
    let mut eyes = world.query_filtered::<&Transform, With<Eye>>();
    let eye = eyes.single(world).map_or(Vec3::ZERO, |eye| eye.translation);
    eye.distance(pivot).clamp(DISTANCES.0, DISTANCES.1)
}

/// Moves the Eye for one frame of a drag. The pointer's motion counts, not its place, which ends at the picture's edge.
fn drag(world: &mut World, way: Way, reach: f32, motion: Vec2) {
    let mut pivot = world.resource::<Pivot>().0;
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let keys = FLIGHT.iter().filter(|(key, _)| keys.pressed(*key));
    let flight: Vec3 = keys.map(|(_, to)| to).sum();
    // The game's clock stands still while editing.
    let seconds = world.resource::<Time<Real>>().delta_secs();
    let size = cameras::view_size(world);
    let mut eyes = world.query_filtered::<(&mut Transform, &Projection), With<Eye>>();
    let Ok((mut eye, Projection::Perspective(optics))) = eyes.single_mut(world) else {
        return;
    };
    match way {
        // The pivot need not be in the middle of the view: it stays where it is seen.
        Way::Orbit => turn(&mut eye, pivot, motion),
        // What is as far away as the pivot stays under the pointer.
        Way::Pan => {
            let depth = (pivot - eye.translation).dot(*eye.forward());
            let metres = 2.0 * (optics.fov / 2.0).tan() / size.y * depth.max(DISTANCES.0);
            let step = eye.rotation * vec3(-motion.x, motion.y, 0.0) * metres;
            eye.translation += step;
            pivot += step;
        }
        Way::Fly => {
            let place = eye.translation;
            turn(&mut eye, place, motion);
            let step = eye.rotation * flight.normalize_or_zero() * reach * seconds;
            eye.translation += step;
            pivot = eye.translation + eye.forward() * reach;
        }
    }
    world.insert_resource(Pivot(pivot));
}

/// Turns the Eye around a point, never over the top.
fn turn(eye: &mut Transform, around: Vec3, motion: Vec2) {
    let (_, pitch, _) = eye.rotation.to_euler(EulerRot::YXZ);
    let upright = FRAC_PI_2 - 0.01;
    let tilt = (pitch - motion.y * RADIANS_PER_PIXEL).clamp(-upright, upright) - pitch;
    let turn = Quat::from_rotation_y(-motion.x * RADIANS_PER_PIXEL)
        * Quat::from_axis_angle(*eye.right(), tilt);
    eye.rotate_around(around, turn);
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

/// Goes towards what is under the pointer, or away, so that it stays there. Over nothing, that is as far away as the pivot.
fn zoom(world: &mut World, at: Vec2, notches: f32) {
    let Ok(Some(ray)) = look::view_ray(world, at) else {
        return;
    };
    let reach = reach(world);
    let hit = look::first_hit(world, ray).map(|hit| hit.point.into());
    let target = hit.unwrap_or(ray.get_point(reach));
    let mut eyes = world.query_filtered::<&mut Transform, With<Eye>>();
    let Ok(mut eye) = eyes.single_mut(world) else {
        return;
    };
    let away = eye.translation - target;
    let distance = away.length().max(DISTANCES.0);
    let left = (distance * NOTCH.powf(notches)).clamp(DISTANCES.0, DISTANCES.1);
    eye.translation = target + away.normalize_or_zero() * left;
    world.insert_resource(Pivot(target));
}
