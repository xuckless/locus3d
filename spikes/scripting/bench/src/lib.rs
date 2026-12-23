//! The same small host surface embedded in four JavaScript engines, for the measurements in `main.rs`.

pub mod jsc;
#[cfg(feature = "lumen")]
pub mod lumen_engine;
#[cfg(feature = "quickjs")]
pub mod quickjs;
#[cfg(feature = "v8")]
pub mod v8_engine;
pub mod world;

/// What the measurements need from an engine. Failures panic: the script is ours.
pub trait Js {
    fn eval(&mut self, source: &str);
    fn call(&mut self, function: &str, dt: f64);
}
