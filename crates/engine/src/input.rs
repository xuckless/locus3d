//! Input as the game sees it, from a person or from the `Hold` command, which goes in as the same messages.
//!
//! Bevy keeps "just pressed" for a frame, and a frame may hold no tick or many. So the game's ticks get input resources of
//! their own, swapped in while they run, in which a press is new for exactly one tick.

use std::collections::BTreeMap;

use bevy::ecs::component::Mutable;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::input::keyboard::{Key, KeyboardInput, keyboard_input_system};
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButtonInput, MouseMotion,
    accumulate_mouse_motion_system, accumulate_mouse_scroll_system, mouse_button_input_system,
};
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::reflect::enums::{DynamicEnum, DynamicVariant, Enum, VariantInfo};
use bevy::reflect::{TypeInfo, Typed};
use bevy::window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow};
use locus_protocol::{Amount, CommandError, PointerButton};

use crate::author::close;
use crate::script::Moment;
use crate::{action, execute, mode};

/// The buttons of the mouse, as scripts call them.
pub const BUTTONS: [(&str, MouseButton); 3] = [
    ("MouseLeft", MouseButton::Left),
    ("MouseMiddle", MouseButton::Middle),
    ("MouseRight", MouseButton::Right),
];

/// What is down: a set small enough for a list.
#[derive(Clone, Default, PartialEq)]
struct Down {
    keys: Vec<KeyCode>,
    buttons: Vec<MouseButton>,
}

#[derive(Resource, Default)]
struct Hold {
    wanted: Down,
    pointer: Vec2,
    /// By action.
    actions: BTreeMap<String, Vec2>,
    /// What the messages sent so far have pressed.
    sent: Down,
}

/// The input resources that are not in place now: the ticks' own, or while a tick runs, the frame's.
#[derive(Resource, Default)]
struct Other {
    keys: ButtonInput<KeyCode>,
    logical: ButtonInput<Key>,
    buttons: ButtonInput<MouseButton>,
    motion: AccumulatedMouseMotion,
    scroll: AccumulatedMouseScroll,
}

/// Bevy's own input systems, reading the messages since the last tick.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct ReadInput;

pub fn plugin(app: &mut App) {
    app.init_resource::<Hold>()
        .init_resource::<Other>()
        .add_systems(
            ReadInput,
            (
                keyboard_input_system,
                mouse_button_input_system,
                accumulate_mouse_motion_system,
                accumulate_mouse_scroll_system,
            ),
        )
        .add_systems(
            RunFixedMainLoop,
            (
                swap.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
                swap.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            ),
        )
        // Else a key let go while the game stands still would stay down in the game. Before the commands: what comes in
        // the frame of a Play was meant for the editor, not for the game's first tick.
        .add_systems(PreUpdate, follow.after(InputSystems).before(execute::work));
}

fn follow(world: &mut World) {
    if !mode::ticking(world) {
        swap(world);
        world.run_schedule(ReadInput);
        swap(world);
    }
}

/// Exchanges the frame's input and the ticks'.
pub fn swap(world: &mut World) {
    fn with<R: Resource<Mutability = Mutable>>(world: &mut World, other: &mut R) {
        std::mem::swap(&mut *world.resource_mut::<R>(), other);
    }
    world.resource_scope(|world, mut other: Mut<Other>| {
        with(world, &mut other.keys);
        with(world, &mut other.logical);
        with(world, &mut other.buttons);
        with(world, &mut other.motion);
        with(world, &mut other.scroll);
    });
}

/// At the start of a tick: sends what the `Hold` command changes, then reads all that came since the last tick.
pub fn deliver(world: &mut World) {
    press(world);
    let pointer = world.resource::<Hold>().pointer;
    if pointer != Vec2::ZERO {
        move_pointer(world, pointer);
    }
    world.run_schedule(ReadInput);
}

/// Sends the presses and releases between what was sent and what is wanted.
fn press(world: &mut World) {
    let mut hold = world.resource_mut::<Hold>();
    let wanted = hold.wanted.clone();
    let sent = std::mem::replace(&mut hold.sent, wanted.clone());
    if sent == wanted {
        return;
    }
    let window = window(world);
    let changes = [
        (&sent, &wanted, ButtonState::Released),
        (&wanted, &sent, ButtonState::Pressed),
    ];
    for (these, others, state) in changes {
        for key_code in these.keys.iter().filter(|key| !others.keys.contains(key)) {
            let logical_key = logical(*key_code);
            let text = match (&logical_key, state) {
                (Key::Character(text), ButtonState::Pressed) => Some(text.clone()),
                _ => None,
            };
            world.write_message(KeyboardInput {
                key_code: *key_code,
                logical_key,
                state,
                text,
                repeat: false,
                window,
            });
        }
        for button in these
            .buttons
            .iter()
            .filter(|button| !others.buttons.contains(button))
        {
            world.write_message(MouseButtonInput {
                button: *button,
                state,
                window,
            });
        }
    }
}

fn move_pointer(world: &mut World, delta: Vec2) {
    world.write_message(MouseMotion { delta });
    let mut windows =
        world.query_filtered::<(Entity, &mut Window, &CursorOptions), With<PrimaryWindow>>();
    let Ok((entity, mut window, options)) = windows.single_mut(world) else {
        return;
    };
    // A caught pointer moves nothing but the camera.
    if options.grab_mode == CursorGrabMode::Locked {
        return;
    }
    let (size, from) = (window.size(), window.cursor_position());
    let position = (from.unwrap_or(size / 2.0) + delta).clamp(Vec2::ZERO, size - 1.0);
    window.set_cursor_position(Some(position));
    world.write_message(CursorMoved {
        window: entity,
        position,
        delta: Some(delta),
    });
}

fn window(world: &mut World) -> Entity {
    let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
    windows.single(world).unwrap_or(Entity::PLACEHOLDER)
}

/// The `Hold` command. An unknown name changes nothing.
pub fn hold(
    world: &mut World,
    keys: &[String],
    buttons: &[PointerButton],
    pointer: [f32; 2],
    actions: &BTreeMap<String, Amount>,
) -> Result<(), CommandError> {
    let actions = action::held(world, actions)?;
    let button = |button: &PointerButton| match button {
        PointerButton::Left => MouseButton::Left,
        PointerButton::Middle => MouseButton::Middle,
        PointerButton::Right => MouseButton::Right,
    };
    let wanted = Down {
        keys: keys
            .iter()
            .map(|name| key(name))
            .collect::<Result<_, _>>()?,
        buttons: buttons.iter().map(button).collect(),
    };
    let mut hold = world.resource_mut::<Hold>();
    hold.wanted = wanted;
    hold.pointer = pointer.into();
    hold.actions = actions;
    Ok(())
}

/// The actions the `Hold` command holds, with their values.
pub fn held(world: &World) -> &BTreeMap<String, Vec2> {
    &world.resource::<Hold>().actions
}

/// Lets go of everything at once, for the end of a game.
pub fn let_go(world: &mut World) {
    let mut hold = world.resource_mut::<Hold>();
    hold.wanted = Down::default();
    hold.pointer = Vec2::ZERO;
    hold.actions.clear();
    press(world);
}

/// For a new game: what was pressed while editing is no input to it.
pub fn forget(world: &mut World) {
    world.insert_resource(Other::default());
}

/// Whether a key or a button of the mouse is down in this tick, or changed since the last.
pub fn is(world: &World, name: &str, moment: Moment) -> Result<bool, CommandError> {
    fn ask<T: Copy + Eq + std::hash::Hash + Send + Sync + 'static>(
        world: &World,
        of: T,
        moment: Moment,
    ) -> bool {
        let input = world.resource::<ButtonInput<T>>();
        match moment {
            Moment::Down => input.pressed(of),
            Moment::Pressed => input.just_pressed(of),
            Moment::Released => input.just_released(of),
        }
    }
    match BUTTONS.iter().find(|(button, _)| *button == name) {
        Some((_, button)) => Ok(ask(world, *button, moment)),
        None => Ok(ask(world, key(name)?, moment)),
    }
}

/// How far the pointer moved since the last tick.
pub fn pointer(world: &World) -> Vec2 {
    world.resource::<AccumulatedMouseMotion>().delta
}

/// Of every key and button that `is` knows.
pub fn names() -> impl Iterator<Item = &'static str> {
    variants::<KeyCode>().chain(BUTTONS.map(|(name, _)| name))
}

/// The names `named` knows.
pub fn variants<T: Typed>() -> impl Iterator<Item = &'static str> {
    let TypeInfo::Enum(info) = T::type_info() else {
        unreachable!("only asked of enums");
    };
    let units = info
        .iter()
        .filter(|variant| matches!(variant, VariantInfo::Unit(_)));
    units.map(VariantInfo::name)
}

fn key(name: &str) -> Result<KeyCode, CommandError> {
    named(name).ok_or_else(|| {
        let close = close(name, names());
        CommandError::BadValue(format!(
            "there is no key {name:?}; close to it: {close:?}; keys are named by place, such as \"KeyW\" or \"Space\""
        ))
    })
}

/// The variant without fields of this name.
pub fn named<T: Enum + FromReflect + Typed>(name: &str) -> Option<T> {
    let TypeInfo::Enum(info) = T::type_info() else {
        return None;
    };
    let VariantInfo::Unit(_) = info.variant(name)? else {
        return None;
    };
    T::from_reflect(&DynamicEnum::new(name.to_owned(), DynamicVariant::Unit))
}

/// What a key means on a US keyboard without modifiers.
fn logical(code: KeyCode) -> Key {
    let name = code.variant_name();
    if let Some(symbol) = ["Key", "Digit", "Numpad"]
        .iter()
        .find_map(|kind| name.strip_prefix(kind))
        && symbol.len() == 1
    {
        return Key::Character(symbol.to_lowercase().into());
    }
    let sideless = name
        .strip_suffix("Left")
        .or(name.strip_suffix("Right"))
        .unwrap_or(name);
    // "ArrowLeft" is a name of its own; "ShiftLeft" is a Shift.
    named(name)
        .or_else(|| named(sideless))
        .unwrap_or(Key::Unidentified(
            bevy::input::keyboard::NativeKey::Unidentified,
        ))
}
