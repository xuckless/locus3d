//! The person's brush, while the tool is `sculpt`: a ring on the ground under the pointer, and strokes over it. A stroke is
//! many passes, one a frame, and one undo step.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::PrimaryWindow;
use locus_protocol::{Brush, CommandError, Hit, Id, Stroke, Tool};

use crate::cameras::{HELP, eye_in_use};
use crate::edit::Gesture;
use crate::execute::{self, Using};
use crate::look;
use crate::terrain::{self, Along};

/// Of the gestures of the pointer. Those that come by the socket count from 1.
const CLIENT: u64 = u64::MAX;
/// How much faster than once a second smoothing, flattening and painting go all the way at full strength.
const HASTE: f32 = 10.0;

#[derive(Resource, Default)]
pub struct Held(pub Stroke);

/// A stroke that is under way.
#[derive(Clone, Copy)]
pub struct Sweep {
    ground: Id,
    brush: Brush,
    /// Where the pass before ended; None while the pointer is beside the ground.
    last: Option<Vec3>,
    gesture: Gesture,
}

/// What the hand did in one frame of a stroke.
struct Pass {
    ground: Id,
    brush: Brush,
    ends: [Vec3; 2],
    radius: f32,
    strength: f32,
    gesture: Gesture,
}

/// The passes that the ground does not show yet. The first stroke gives a terrain its picture, and while that is read the
/// hand goes on, or is done and begins another one.
#[derive(Resource, Default)]
struct Passes {
    waiting: VecDeque<Pass>,
    /// How many strokes there were.
    strokes: u64,
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct Ring;

pub fn plugin(app: &mut App) {
    app.init_resource::<Held>()
        .init_resource::<Passes>()
        .insert_gizmo_config(
            Ring,
            GizmoConfig {
                line: GizmoLineConfig {
                    width: 3.0,
                    ..default()
                },
                // Else hills would hide it, and the ground it lies on.
                depth_bias: -1.0,
                render_layers: HELP,
                ..default()
            },
        )
        .add_systems(
            PreUpdate,
            (|world: &mut World| {
                lay(world);
            })
            .before(execute::work),
        )
        .add_systems(Update, ring.pipe(draw));
}

pub fn take(world: &mut World, stroke: Stroke) -> Result<(), CommandError> {
    let fits = |size: f32| size.is_finite() && size >= 0.0;
    if !(fits(stroke.radius) && fits(stroke.strength) && stroke.radius > 0.0) {
        return Err(CommandError::BadValue(
            "a brush's radius is above zero, and its strength not below".into(),
        ));
    }
    world.insert_resource(Held(stroke));
    world.insert_resource(Using(Tool::Sculpt));
    Ok(())
}

/// The ground at a point of the view, whatever stands on it.
fn under(world: &mut World, point: Vec2) -> Option<Hit> {
    let ray = look::view_ray(world, point).ok()??;
    terrain::first_hit(world, ray)
}

impl Sweep {
    /// None if the brush is not in use, or there is no ground.
    pub fn begin(world: &mut World, point: Vec2) -> Option<Self> {
        if world.resource::<Using>().0 != Tool::Sculpt {
            return None;
        }
        let hit = under(world, point)?;
        let brush = match world.resource::<Held>().0.brush {
            // Else each pass would take that of its own first place.
            Brush::Flatten { height: None } => Brush::Flatten {
                height: Some(hit.point[1]),
            },
            brush => brush,
        };
        let mut passes = world.resource_mut::<Passes>();
        passes.strokes += 1;
        Some(Self {
            ground: hit.id,
            brush,
            last: Some(hit.point.into()),
            gesture: Gesture {
                client: CLIENT,
                number: passes.strokes,
            },
        })
    }

    /// One frame of it. None when it can't go on.
    pub fn go_on(mut self, world: &mut World, point: Option<Vec2>) -> Option<Self> {
        let hit = point.and_then(|point| under(world, point));
        let here = hit
            .filter(|hit| terrain::are_joined(world, self.ground, hit.id))
            .map(|hit| Vec3::from(hit.point));
        let last = std::mem::replace(&mut self.last, here);
        let Some(here) = here else {
            return Some(self);
        };
        let seconds = world.resource::<Time<Real>>().delta_secs();
        let Stroke {
            radius, strength, ..
        } = world.resource::<Held>().0;
        let pass = Pass {
            ground: self.ground,
            brush: self.brush,
            ends: [last.unwrap_or(here), here],
            radius,
            strength: match self.brush {
                Brush::Raise | Brush::Lower => strength * seconds,
                _ => (strength * seconds * HASTE).min(1.0),
            },
            gesture: self.gesture,
        };
        world.resource_mut::<Passes>().waiting.push_back(pass);
        lay(world).then_some(self)
    }
}

/// Whether the ground is behind the hand.
pub fn waits(world: &World) -> bool {
    !world.resource::<Passes>().waiting.is_empty()
}

/// Makes of the ground what the hand did, as soon as the ground is there. False if it can't be done.
fn lay(world: &mut World) -> bool {
    while waits(world) && terrain::settle(world) {
        let waiting = &mut world.resource_mut::<Passes>().waiting;
        let pass = waiting.pop_front().expect("asked above");
        let along = Along::Move(pass.ends.map(Vec3::into));
        if let Err(error) = terrain::sculpt(
            world,
            pass.ground,
            pass.brush,
            along,
            pass.radius,
            pass.strength,
            Some(pass.gesture),
        ) {
            error!("the brush does nothing: {error}");
            world.resource_mut::<Passes>().waiting.clear();
            return false;
        }
    }
    true
}

/// The places on the ground that are as far from the pointer as the brush goes, all around; None beside the ground.
fn ring(world: &mut World) -> Vec<Option<Vec3>> {
    const CORNERS: usize = 96;
    /// Above any ground.
    const HIGH: f32 = 1e4;
    if world.resource::<Using>().0 != Tool::Sculpt || eye_in_use(world).is_none() {
        return Vec::new();
    }
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let pointer = (windows.single(world).ok()).and_then(Window::physical_cursor_position);
    let Some(middle) = pointer.and_then(|point| under(world, point)) else {
        return Vec::new();
    };
    let radius = world.resource::<Held>().0.radius;
    let around = (0..=CORNERS).map(|corner| {
        let angle = corner as f32 / CORNERS as f32 * std::f32::consts::TAU;
        let at = Vec3::from(middle.point) + vec3(angle.cos(), 0.0, angle.sin()) * radius;
        let down = Ray3d::new(at.with_y(HIGH), Dir3::NEG_Y);
        terrain::first_hit(world, down).map(|hit| Vec3::from(hit.point))
    });
    around.collect()
}

fn draw(In(ring): In<Vec<Option<Vec3>>>, mut gizmos: Gizmos<Ring>) {
    for side in ring.windows(2) {
        if let [Some(from), Some(to)] = side {
            gizmos.line(*from, *to, Color::WHITE);
        }
    }
}
