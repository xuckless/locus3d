//! Gamepads and fingers for tests.

use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
    RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::common::Engine;

impl Engine {
    pub fn gamepad(&mut self) -> Entity {
        let gamepad = self.0.world_mut().spawn_empty().id();
        self.0.world_mut().write_message(GamepadConnectionEvent {
            gamepad,
            connection: GamepadConnection::Connected {
                name: "of the test".into(),
                vendor_id: None,
                product_id: None,
            },
        });
        self.0.update();
        gamepad
    }

    pub fn touch(&mut self, phase: TouchPhase, id: u64, position: Vec2) {
        let mut windows = (self.0.world_mut()).query_filtered::<Entity, With<PrimaryWindow>>();
        let window = windows.single(self.0.world()).unwrap();
        self.0.world_mut().write_message(TouchInput {
            phase,
            position,
            window,
            force: None,
            id,
        });
    }

    pub fn send(&mut self, event: RawGamepadEvent) {
        self.0.world_mut().write_message(event);
    }
}

pub fn button(gamepad: Entity, button: GamepadButton, value: f32) -> RawGamepadEvent {
    RawGamepadEvent::Button(RawGamepadButtonChangedEvent {
        gamepad,
        button,
        value,
    })
}

// Not every test moves a stick.
#[allow(dead_code)]
pub fn axis(gamepad: Entity, axis: GamepadAxis, value: f32) -> RawGamepadEvent {
    RawGamepadEvent::Axis(RawGamepadAxisChangedEvent {
        gamepad,
        axis,
        value,
    })
}
