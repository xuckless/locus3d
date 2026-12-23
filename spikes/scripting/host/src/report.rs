//! What scripts tell the engine: loads, log lines and errors with their source position.

use bevy::prelude::Resource;
use std::{fmt, path::PathBuf};

pub use crate::ecs::wit::logging::Level;

/// Everything scripts reported, oldest first.
#[derive(Resource, Default)]
pub struct ScriptLog(pub Vec<ScriptEvent>);

#[derive(Debug)]
pub enum ScriptEvent {
    Loaded(PathBuf),
    Said(PathBuf, Level, String),
    Failed(ScriptError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Syntax, types or the Rust compiler. A running version keeps running.
    Compile,
    /// Top-level code or a missing `tick`. A running version keeps running.
    Load,
    /// Inside `tick`. The script stops until its source changes.
    Tick,
}

/// Where an error happened, as exactly as the host can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    Line {
        line: u32,
        column: Option<u32>,
    },
    /// Lumen records only function names for errors thrown inside functions.
    Function(String),
    Unknown,
}

#[derive(Debug, Clone)]
pub struct ScriptError {
    pub script: PathBuf,
    pub stage: Stage,
    pub at: At,
    pub message: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.script.display())?;
        match &self.at {
            At::Line {
                line,
                column: Some(column),
            } => write!(f, ":{line}:{column}")?,
            At::Line { line, column: None } => write!(f, ":{line}")?,
            At::Function(name) => write!(f, " in {name}()")?,
            At::Unknown => {}
        }
        write!(f, " [{:?}] {}", self.stage, self.message)
    }
}
