//! What a Rust script links against: `script.wit` in the form scripts see, and `script!` to export the tick. Any type
//! that serde reads and writes can stand for a component; `json!` makes one on the spot.

/// In its own module because the generated export macro also lands in the crate root.
#[doc(hidden)]
pub mod bindings {
    wit_bindgen::generate!({
        path: "wit",
        world: "script",
        pub_export_macro: true,
        export_macro_name: "export_script",
    });
}

use bindings::locus::script::{
    animation, effects, entities, input, minds, physics, saves, signals, sounds, words,
};
use serde::{Serialize, de::DeserializeOwned};

pub use bindings::locus::script::logging::{Level, log};
pub use physics::{Hit, Velocity};
pub use serde;
pub use serde_json::{Value, json};

/// An entity's lasting id, the one commands use.
pub type Id = u64;
pub type Vec3 = (f32, f32, f32);
/// The error says what would have worked.
pub type Result<T> = std::result::Result<T, String>;

fn text(value: impl Serialize) -> Result<String> {
    serde_json::to_string(&value).map_err(|error| error.to_string())
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Entities that have every component in `with` and none in `without`, lowest id first.
pub fn query(with: &[&str], without: &[&str]) -> Result<Vec<Id>> {
    entities::query(&owned(with), &owned(without))
}
/// A copy of a component, if the entity has it.
pub fn get<T: DeserializeOwned>(entity: Id, component: &str) -> Result<Option<T>> {
    let read = |json: String| serde_json::from_str(&json).map_err(|error| error.to_string());
    entities::get(entity, component)?.map(read).transpose()
}
/// Changes a component the entity has. Fields left out stay as they are.
pub fn set(entity: Id, component: &str, value: impl Serialize) -> Result<()> {
    entities::set(entity, component, &text(value)?)
}
/// Puts components on an entity, by type name. Fields left out get their default.
pub fn add(entity: Id, components: impl Serialize) -> Result<()> {
    entities::add(entity, &text(components)?)
}
pub fn remove(entity: Id, components: &[&str]) -> Result<()> {
    entities::remove(entity, &owned(components))
}
/// A Transform is added when none is given. Stop takes away what the game spawned.
pub fn spawn(components: impl Serialize, parent: Option<Id>) -> Result<Id> {
    entities::spawn(&text(components)?, parent)
}
pub use entities::{despawn, place, read_transforms, write_transforms};

/// Held in this tick: an action of the project's input.json, or else a key or a button of the mouse.
pub fn down(name: &str) -> Result<bool> {
    input::is(name, input::Moment::Down)
}
/// Went down since the last tick.
pub fn pressed(name: &str) -> Result<bool> {
    input::is(name, input::Moment::Pressed)
}
/// Was let go since the last tick.
pub fn released(name: &str) -> Result<bool> {
    input::is(name, input::Moment::Released)
}
pub use input::{pointer, rumble, use_context};
/// How much of an action there is: right and up for a 2D axis, else the second is 0.
pub fn value(action: &str) -> Result<(f32, f32)> {
    let amount = input::value(action)?;
    Ok((amount[0], amount.get(1).copied().unwrap_or_default()))
}
/// Sets parameters of the entity's AnimationGraph by name. The others stay as they are. What it plays is in its
/// AnimationState: `layers[0].playing[0].state`.
pub fn animate(entity: Id, parameters: &[(&str, f32)]) -> Result<()> {
    let owned = |(name, value): &(&str, f32)| ((*name).to_owned(), *value);
    animation::animate(entity, &parameters.iter().map(owned).collect::<Vec<_>>())
}
/// Plays an effect file once, such as "effects/sparks.effect.json", at a place and with its Y along a direction.
pub use effects::burst;
/// Plays a sound file once, such as "sounds/hit.wav": at a place, or without one everywhere alike. `with` has fields of a
/// Sound, such as `json!({"volume": 0.5})`, and in `by` the id of who makes it, so that those with Senses hear that one.
pub fn play_sound(file: &str, at: Option<Vec3>, with: impl Serialize) -> Result<()> {
    sounds::play(file, at, &text(with)?)
}
/// How loud a bus is, from 0 to 1, until the game ends: "All", "Music", "Effects" or "Voices".
pub use sounds::set_volume;
/// Calls the functions that the entity's Connections name for this signal, at the end of this tick.
pub fn emit(entity: Id, signal: &str, data: impl Serialize) -> Result<()> {
    signals::emit(entity, signal, &text(data)?)
}
/// A message of the files in `locales/` in the player's language, or in the fallback, or else its key. A `Label` does this
/// itself by its `key`. `values` is what it needs, such as `json!({"coins": 3})`.
pub fn translate(key: &str, values: impl Serialize) -> Result<String> {
    words::translate(key, &text(values)?)
}
/// The player's language from now on and in every game after, by its file in `locales/`: "de". None: that of the system.
pub use words::use_language;
/// Keeps the game under a name, with all that is otherwise than in its scene, after this tick. What a script holds in statics
/// is kept by two functions given to `script!`: `saving` gives anything that serde writes, and `loading` gets it back as its
/// data when the game is loaded. `about` is for a menu.
pub fn save_game(name: &str, about: impl Serialize) -> Result<()> {
    saves::save_game(name, &text(about)?)
}
/// The newest first, each with `name`, `time` (seconds since 1970), `tick`, `scene`, `about` and `error`.
pub fn saved_games() -> Result<Vec<Value>> {
    serde_json::from_str(&saves::saved_games()?).map_err(|error| error.to_string())
}
pub use saves::{delete_game, load_game};
/// Asks the language model that speaks for an entity with a Persona, such as
/// `json!({"text": "Who goes there?", "by": "player"})`; also with `choices`, `sees` and `words`. The answer comes in its
/// Dialogue over the ticks to come, and with the signals "answered", "chose" or "speechless".
pub fn ask(entity: Id, question: impl Serialize) -> Result<()> {
    minds::ask(entity, &text(question)?)
}
pub use physics::{cast, get_velocity as velocity, push, set_velocity};

#[macro_export]
macro_rules! info { ($($text:tt)*) => { $crate::log($crate::Level::Info, &format!($($text)*)) } }
#[macro_export]
macro_rules! warn { ($($text:tt)*) => { $crate::log($crate::Level::Warn, &format!($($text)*)) } }
#[macro_export]
macro_rules! error { ($($text:tt)*) => { $crate::log($crate::Level::Error, &format!($($text)*)) } }

/// A panic tells its message before it traps, because the trap itself only knows where it was.
#[doc(hidden)]
pub fn tell_panics() {
    std::panic::set_hook(Box::new(|panic| {
        log(Level::Error, panic.payload_as_str().unwrap_or("panicked"));
    }));
}

/// The data of a signal as the type its function takes.
#[doc(hidden)]
pub fn data<T: DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).unwrap_or_else(|error| panic!("the signal's data {json}: {error}"))
}

/// What a function gives back to a Behaviour.
#[doc(hidden)]
pub fn answer(answer: impl Serialize) -> String {
    text(answer).unwrap_or_else(|error| panic!("the answer can't be written as JSON: {error}"))
}

/// Exports `$tick: fn(&[Id], f32)` as the script, and after it the functions that signals call, each a
/// `fn(this: Id, data: T, from: Id)` with any `T` that serde reads, such as `Value`. For a Behaviour they may give something
/// back.
#[macro_export]
macro_rules! script {
    ($tick:path $(, $function:ident)* $(,)?) => {
        struct Exported;
        impl $crate::bindings::Guest for Exported {
            fn tick(mine: Vec<$crate::Id>, dt: f32) {
                $crate::tell_panics();
                $tick(&mine, dt)
            }
            fn functions() -> Vec<String> {
                vec![$(stringify!($function).into()),*]
            }
            fn receive(function: String, _this: $crate::Id, _data: String, _from: $crate::Id) -> String {
                $crate::tell_panics();
                match function.as_str() {
                    $(stringify!($function) => $crate::answer($function(_this, $crate::data(&_data), _from)),)*
                    _ => unreachable!("the engine calls only what `functions` names"),
                }
            }
        }
        $crate::bindings::export_script!(Exported with_types_in $crate::bindings);
    };
}
