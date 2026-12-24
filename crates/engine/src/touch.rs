//! Fingers on a screen as inputs for actions. One that goes down on the left half is a stick, whose middle is where it went
//! down. One on the right half turns, as the pointer does, and is a tap if it goes up again without having moved. One on the
//! game's interface is neither.

use bevy::ecs::system::SystemState;
use bevy::input::InputSystems;
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::window::{AppLifecycle, PrimaryWindow};
use locus_protocol::Mode;

use crate::mode::Game;
use crate::{execute, interface};

/// How far a finger pushes the stick to its end, in logical pixels, of which a phone has 160 to the inch.
const REACH: f32 = 60.0;
/// A finger that is to stay where it is still moves by this much.
const STILL: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Stick,
    Turn,
    /// It went down on the game's interface.
    Interface,
}

struct Finger {
    id: u64,
    side: Side,
    from: Vec2,
    at: Vec2,
    moved: bool,
}

#[derive(Resource, Default)]
pub struct Fingers {
    down: Vec<Finger>,
    /// Of those that turn, since the last tick.
    motion: Vec2,
    /// Since the last tick.
    tapped: bool,
    pokes: Vec<Poke>,
}

/// A finger on the interface that moved or went up. In pixels of the view.
#[derive(Clone, Copy)]
pub struct Poke {
    pub from: Vec2,
    pub at: Vec2,
    pub by: Vec2,
    pub is_up: bool,
    /// Further than one that is to stay where it is.
    pub moved: bool,
}

/// What the fingers did in one tick.
pub struct Touched {
    /// Right and up, at most 1 long.
    pub stick: Vec2,
    /// Right and down, in logical pixels, as of the pointer.
    pub motion: Vec2,
    pub tapped: bool,
}

impl Fingers {
    /// For the tick that begins.
    pub fn take(&mut self) -> Touched {
        let stick = self.down.iter().find(|finger| finger.side == Side::Stick);
        let pushed = stick.map_or(Vec2::ZERO, |finger| (finger.at - finger.from) / REACH);
        Touched {
            stick: (pushed * vec2(1.0, -1.0)).clamp_length_max(1.0),
            motion: std::mem::take(&mut self.motion),
            tapped: std::mem::take(&mut self.tapped),
        }
    }

    /// The same of those on the interface.
    pub fn take_pokes(&mut self) -> Vec<Poke> {
        std::mem::take(&mut self.pokes)
    }

    /// `middle` is that of the screen, and `scale` how many pixels one of the touch's is.
    fn follow(&mut self, touch: &TouchInput, middle: f32, scale: f32, on_interface: bool) {
        let poke = |finger: &Finger, is_up| Poke {
            from: finger.from * scale,
            at: touch.position * scale,
            by: (touch.position - finger.at) * scale,
            is_up,
            moved: finger.moved,
        };
        let known = (self.down.iter()).position(|finger| finger.id == touch.id);
        match (touch.phase, known) {
            (TouchPhase::Started, None) => self.down.push(Finger {
                id: touch.id,
                side: match touch.position.x < middle {
                    _ if on_interface => Side::Interface,
                    true => Side::Stick,
                    false => Side::Turn,
                },
                from: touch.position,
                at: touch.position,
                moved: false,
            }),
            (TouchPhase::Moved, Some(finger)) => {
                let finger = &mut self.down[finger];
                finger.moved |= touch.position.distance(finger.from) > STILL;
                match finger.side {
                    Side::Stick => {}
                    Side::Turn => self.motion += touch.position - finger.at,
                    Side::Interface => self.pokes.push(poke(finger, false)),
                }
                finger.at = touch.position;
            }
            (TouchPhase::Ended, Some(finger)) => {
                let finger = self.down.remove(finger);
                match finger.side {
                    Side::Stick => {}
                    Side::Turn => self.tapped |= !finger.moved,
                    Side::Interface => self.pokes.push(poke(&finger, true)),
                }
            }
            (TouchPhase::Canceled, Some(finger)) => {
                self.down.remove(finger);
            }
            // One that was down before the game began.
            _ => {}
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Fingers>()
        .add_systems(PreUpdate, follow.after(InputSystems).before(execute::work));
}

fn follow(
    world: &mut World,
    touches: &mut SystemState<MessageReader<TouchInput>>,
    lives: &mut SystemState<MessageReader<AppLifecycle>>,
) {
    let plays = world.resource::<Game>().mode() != Mode::Edit;
    let left = lives
        .get_mut(world)
        .is_ok_and(|mut lives| lives.read().any(|life| !life.is_active()));
    // Of an app that goes to the background nobody says that the fingers went up.
    if left || !plays {
        world.insert_resource(Fingers::default());
    }
    let touches: Vec<TouchInput> = (touches.get_mut(world)).map_or_else(
        |_| Vec::new(),
        |mut touches| touches.read().copied().collect(),
    );
    if touches.is_empty() || !plays {
        return;
    }
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let window = windows.single(world);
    let (middle, scale) = window.map_or((0.0, 1.0), |window| {
        (window.width() / 2.0, window.scale_factor())
    });
    for touch in touches {
        let on_interface =
            touch.phase == TouchPhase::Started && interface::is_at(world, touch.position * scale);
        let mut fingers = world.resource_mut::<Fingers>();
        fingers.follow(&touch, middle, scale, on_interface);
    }
}
