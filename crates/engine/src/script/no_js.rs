//! Stands in for `js.rs` on Android, for which V8 has no prebuilt library: every script in TypeScript or JavaScript ends in
//! an error that says so.

use std::path::Path;

use bevy::prelude::World;
use locus_protocol::Level;
use serde_json::Value;

use super::build::unplaced;
use super::{Failure, Program, Sources};
use crate::signal::Call;

/// There is none.
pub enum JsProgram {}

impl JsProgram {
    pub fn start(_: &Path, _: &str, _: &str, _: &mut Sources) -> Result<Self, Failure> {
        Err(
            unplaced("TypeScript and JavaScript do not run on Android yet; a script in Rust does")
                .into(),
        )
    }
}

impl Program for JsProgram {
    fn tick(&mut self, _: &mut World, _: &[u64], _: f32) -> Result<(), Failure> {
        match *self {}
    }

    fn functions(&self) -> &[String] {
        match *self {}
    }

    fn receive(&mut self, _: &mut World, _: &Call) -> Result<Value, Failure> {
        match *self {}
    }

    fn said(&mut self) -> Vec<(Level, String)> {
        match *self {}
    }
}
