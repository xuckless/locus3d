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

use bindings::locus::script::{entities, input, physics};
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
pub use entities::{despawn, read_transforms, write_transforms};

/// Held in this tick.
pub fn down(key: &str) -> Result<bool> {
    input::is(key, input::Moment::Down)
}
/// Went down since the last tick.
pub fn pressed(key: &str) -> Result<bool> {
    input::is(key, input::Moment::Pressed)
}
/// Was let go since the last tick.
pub fn released(key: &str) -> Result<bool> {
    input::is(key, input::Moment::Released)
}
pub use input::pointer;
pub use physics::{cast, get_velocity as velocity, push, set_velocity};

#[macro_export]
macro_rules! info { ($($text:tt)*) => { $crate::log($crate::Level::Info, &format!($($text)*)) } }
#[macro_export]
macro_rules! warn { ($($text:tt)*) => { $crate::log($crate::Level::Warn, &format!($($text)*)) } }
#[macro_export]
macro_rules! error { ($($text:tt)*) => { $crate::log($crate::Level::Error, &format!($($text)*)) } }

/// Exports `$tick: fn(&[Id], f32)` as the script. A panic tells its message before it traps, because the trap itself only
/// knows where it was.
#[macro_export]
macro_rules! script {
    ($tick:path) => {
        struct Exported;
        impl $crate::bindings::Guest for Exported {
            fn tick(mine: Vec<$crate::Id>, dt: f32) {
                std::panic::set_hook(Box::new(|panic| {
                    let text = panic.payload_as_str().unwrap_or("panicked");
                    $crate::log($crate::Level::Error, text);
                }));
                $tick(&mine, dt)
            }
        }
        $crate::bindings::export_script!(Exported with_types_in $crate::bindings);
    };
}
