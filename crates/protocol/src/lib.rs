//! What people, scripts and agents can ask of a running engine. This is the one list: the editor's actions and the MCP
//! tools both come from [`Command`]. To add an ability, add a variant here and a row where the engine executes it.

mod client;
mod wire;

use std::collections::BTreeMap;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use client::{Client, ClientError};
pub use wire::{engine_socket, find_engines, read_message, write_message};

/// An entity's lasting name: the same across undo, play and stop, and saving. Never reused in one scene.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Id(pub u64);

/// Component values by type name, short ("Transform") or full where two types share a short name.
pub type Components = BTreeMap<String, Value>;

/// One thing to do. Doc comments are what an agent reads as the tool's description.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// What the engine is doing: mode, tick, open scene, whether there is something to undo.
    Status {},
    /// List the component types that can be put on entities, with the JSON schema of their values.
    Types {},
    /// Find entities that have every component in `with` and none in `without`. Values of the types in `fetch` come back.
    /// With empty lists: every entity in the scene.
    Query {
        #[serde(default)]
        with: Vec<String>,
        #[serde(default)]
        without: Vec<String>,
        #[serde(default)]
        fetch: Vec<String>,
    },
    /// Read one entity with all its component values.
    Get { id: Id },

    /// Make an entity. A Transform is added when none is given. Can be undone.
    Spawn {
        #[serde(default)]
        components: Components,
        #[serde(default)]
        parent: Option<Id>,
    },
    /// Delete an entity and its children. Can be undone.
    Despawn { id: Id },
    /// Put components on an entity, replacing the ones it has. Fields left out get their default. Can be undone.
    Insert { id: Id, components: Components },
    /// Take components off an entity. Can be undone.
    Remove { id: Id, components: Vec<String> },
    /// Change one field, for example component "Transform", path "translation.x". Can be undone.
    Set {
        id: Id,
        component: String,
        path: String,
        value: Value,
    },
    /// Move an entity under another, or to the top with no parent. Its local Transform stays. Can be undone.
    Reparent {
        id: Id,
        #[serde(default)]
        parent: Option<Id>,
    },
    /// Take back the last edit.
    Undo {},
    /// Do the last undone edit again.
    Redo {},

    /// Run the game from the scene as it is now, or go on after a pause.
    Play {},
    /// Hold the simulation. The world stays as it is.
    Pause {},
    /// While paused, run exactly this many fixed ticks.
    Step { ticks: u32 },
    /// End the game and put the scene back as it was before Play.
    Stop {},

    /// Empty the scene. The undo history goes too.
    NewScene {},
    /// Open a scene file in place of the current one. The undo history goes too.
    Open { path: PathBuf },
    /// Write the scene to a file; with no path, to the one it came from.
    Save {
        #[serde(default)]
        path: Option<PathBuf>,
    },

    /// Choose the entities the editor shows and its gizmo moves; an empty list chooses none. Not an edit: undo skips it.
    Select { ids: Vec<Id> },
    /// Choose what dragging the gizmo in the view does.
    UseTool { tool: Tool },
    /// The entity seen at a point of the view, in pixels from its top left.
    Pick { x: f32, y: f32 },
    /// Save what the camera sees as a PNG. Answers once the file is written.
    Screenshot { path: PathBuf },
    /// End the engine process.
    Quit {},
}

/// What the engine is doing. The transitions are the table in the engine's `mode` module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The scene is being edited; nothing simulates.
    Edit,
    Playing,
    Paused,
}

/// What the gizmo on the selected entities does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// No gizmo: clicks only choose.
    Select,
    Move,
    Rotate,
    Scale,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Status {
    pub mode: Mode,
    /// Fixed ticks run since Play.
    pub tick: u64,
    /// Grows with every change to the scene.
    pub revision: u64,
    pub scene: Option<PathBuf>,
    /// The scene differs from its file.
    pub unsaved: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub selected: Vec<Id>,
    pub tool: Tool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Entity {
    pub id: Id,
    pub parent: Option<Id>,
    /// Its Name component, if it has one.
    pub name: Option<String>,
    pub components: Components,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Type {
    /// The name commands take.
    pub name: String,
    pub schema: Value,
    pub default: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "is", content = "value", rename_all = "snake_case")]
pub enum Reply {
    Done,
    Status(Status),
    Types(Vec<Type>),
    Entities(Vec<Entity>),
    Entity(Entity),
    Spawned(Id),
    Picked(Option<Id>),
}

/// Why a command did nothing. A failed command never leaves a half-made change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[serde(tag = "error", content = "detail", rename_all = "snake_case")]
pub enum CommandError {
    #[error("there is no entity {}", .0.0)]
    NoEntity(Id),
    #[error("there is no component type {0:?}, or it can't be edited")]
    NoType(String),
    #[error("the entity has no {0}")]
    NoComponent(String),
    #[error("the value does not fit: {0}")]
    BadValue(String),
    #[error("an entity can't be moved under itself or its own child")]
    ParentLoop,
    #[error("nothing to undo or redo")]
    NoHistory,
    #[error("not possible while the engine is in {0:?} mode")]
    WrongMode(Mode),
    #[error("the scene has no file yet: give a path")]
    NoPath,
    #[error("file: {0}")]
    File(String),
    #[error("nothing to see: {0}")]
    NoView(String),
}

/// News every client gets, whoever caused it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "value", rename_all = "snake_case")]
pub enum Event {
    /// Something in the status changed. At most one a frame; while playing, motion alone sends none.
    Changed(Status),
    Log(Log),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Log {
    pub level: Level,
    /// Who says it: a Rust module or a script file.
    pub from: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Any number the client has not used yet; the answer carries it.
    pub number: u64,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromEngine {
    Answer {
        number: u64,
        result: Result<Reply, CommandError>,
    },
    News(Event),
}
