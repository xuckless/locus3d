//! Stands in for `js.rs` on Android, for which V8 has no prebuilt library: every script in TypeScript or JavaScript ends in
//! an error that says so.

use bevy::prelude::World;
use locus_protocol::{Level, ScriptError};
use serde_json::Value;

use super::Program;
use super::build::unplaced;
use crate::signal::Call;

/// There is none.
pub enum JsProgram {}

impl JsProgram {
    pub fn start(_path: &str, _source: &str) -> Result<Self, ScriptError> {
        Err(unplaced(
            "TypeScript and JavaScript do not run on Android yet; a script in Rust does",
        ))
    }
}

impl Program for JsProgram {
    fn tick(&mut self, _: &mut World, _: &[u64], _: f32) -> Result<(), ScriptError> {
        match *self {}
    }

    fn functions(&self) -> &[String] {
        match *self {}
    }

    fn receive(&mut self, _: &mut World, _: &Call) -> Result<Value, ScriptError> {
        match *self {}
    }

    fn said(&mut self) -> Vec<(Level, String)> {
        match *self {}
    }
}
