//! Fingers on a screen as inputs for actions. One that goes down on the left half is a stick, whose middle is where it went
//! down. One on the right half turns, as the pointer does, and is a tap if it goes up again without having moved.

use bevy::input::InputSystems;
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::window::{AppLifecycle, PrimaryWindow};
use locus_protocol::Mode;

use crate::execute;
use crate::mode::Game;

/// How far a finger pushes the stick to its end, in logical pixels, of which a phone has 160 to the inch.
const REACH: f32 = 60.0;
/// A finger that is to stay where it is still moves by this much.
const STILL: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Stick,
    Turn,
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

    fn follow(&mut self, touch: &TouchInput, middle: f32) {
        let known = (self.down.iter()).position(|finger| finger.id == touch.id);
        match (touch.phase, known) {
            (TouchPhase::Started, None) => self.down.push(Finger {
                id: touch.id,
                side: match touch.position.x < middle {
                    true => Side::Stick,
                    false => Side::Turn,
                },
                from: touch.position,
                at: touch.position,
                moved: false,
            }),
            (TouchPhase::Moved, Some(finger)) => {
                let finger = &mut self.down[finger];
                if finger.side == Side::Turn {
                    self.motion += touch.position - finger.at;
                }
                finger.at = touch.position;
                finger.moved |= finger.at.distance(finger.from) > STILL;
            }
            (TouchPhase::Ended, Some(finger)) => {
                let finger = self.down.remove(finger);
                self.tapped |= finger.side == Side::Turn && !finger.moved;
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
    game: Res<Game>,
    mut touches: MessageReader<TouchInput>,
    mut lives: MessageReader<AppLifecycle>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut fingers: ResMut<Fingers>,
) {
    let plays = game.mode() != Mode::Edit;
    // Of an app that goes to the background nobody says that the fingers went up.
    if lives.read().any(|life| !life.is_active()) || !plays {
        *fingers = Fingers::default();
    }
    let middle = windows.single().map_or(0.0, |window| window.width() / 2.0);
    for touch in touches.read() {
        if plays {
            fingers.follow(touch, middle);
        }
    }
}
