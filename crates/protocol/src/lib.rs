//! What people, scripts and agents can ask of a running engine. This is the one list: the editor's actions and the MCP
//! tools both come from [`Command`]. To add an ability, add a variant here and a row where the engine executes it.

mod client;
mod wire;

use std::collections::BTreeMap;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Unix sockets. Windows has them too, and Rust's own library none for it.
pub mod socket {
    #[cfg(unix)]
    pub use std::os::unix::net::{UnixListener, UnixStream};
    #[cfg(windows)]
    pub use uds_windows::{UnixListener, UnixStream};
}

pub use client::{Client, ClientError};
pub use wire::{engine_socket, find_engines, read_message, write_message};

/// An entity's lasting name: the same across undo, play and stop, and saving. Never reused in one scene.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Id(pub u64);

impl Id {
    /// From here on, the ids of entities that an `Instance` or a `Model` brings: worked out from the id of the entity with
    /// it and the one they have in their own file. Below 2^53, so that JavaScript holds them.
    pub const FIRST_INNER: Self = Self(1 << 52);

    /// Whether the entity comes from a scene or a model that stands in this one.
    pub fn is_inner(self) -> bool {
        self >= Self::FIRST_INNER
    }
}

/// Component values by type name, short ("Transform") or full where two types share a short name.
pub type Components = BTreeMap<String, Value>;

/// One thing to do. Doc comments are what an agent reads as the tool's description. Paths are absolute: the engine may run
/// in another directory than the caller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// What the engine is doing: mode, tick, open scene, whether there is something to undo.
    Status {},
    /// List the component types that can be put on entities, with the JSON schema of their values.
    Types {},
    /// List the scripts that entities use, by file, with their state and last error. Waits until all are built. In a scene
    /// being edited each is built and started once to check it; nothing of it runs.
    Scripts {},
    /// List who hears whose signals: every entry of a Connections component, with what is wrong with it, such as a target
    /// that is gone or a function its script does not export. Waits until all scripts are built.
    ///
    /// Give the entity that emits the component Connections: [{"signal": "touched", "target": 7, "function": "open"}]
    /// calls the exported function open(self, data, from) of entity 7's script. The engine emits "touched" and "parted"
    /// when a body begins and ends to touch another or a Trigger, whose id is the data, and "removed" when an entity is deleted, with
    /// its components as data. Scripts and the emit command emit any other.
    Connections {},
    /// List what an entity's model can play: the animations in its glTF file, by name, with their length.
    Animations { id: Id },
    /// Show an entity's model as one of its animations has it at a time, to look at while the scene is being edited.
    /// Nothing is changed by it: pictures, `look` and the editor's view show the pose, and `get`, `query`, undo
    /// and `save` don't know of it. One model at a time, until the next `pose` or the
    /// beginning of the game.
    Pose {
        id: Id,
        /// None: the model is again as it stands in the scene.
        #[serde(default)]
        animation: Option<String>,
        /// Past its end, its last pose.
        #[serde(default)]
        seconds: f32,
    },
    /// Show the scene as an entity's Timeline has it at a time, to look at while the scene is being edited. As with `pose`
    /// nothing is changed by it. One moment at a time, until the next `seek` or the beginning of the game. What a person moves
    /// in the view while it is shown gets keys at that time.
    Seek {
        id: Id,
        /// None: the scene is again as it is.
        #[serde(default)]
        seconds: Option<f32>,
    },
    /// Make a key in a Timeline: from `value`, or from the field as it is seen, in the moment of the Timeline that is shown or
    /// else in the scene. A key that is there at that time gets the value. The `ease` is that of the key before; `set` changes it, and moves and takes
    /// away keys. One undo step.
    Key {
        /// The entity with the Timeline.
        id: Id,
        /// What it moves or changes. Also itself.
        entity: Id,
        seconds: f32,
        /// None, with `path`: where the entity is and how it is turned.
        #[serde(default)]
        component: Option<String>,
        /// Such as "translation.x".
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        value: Option<Value>,
    },
    /// Bend a limb of a model so that its end comes to a place: a hand, a foot, any node with two others above it, as an
    /// arm has the upper arm and the forearm. The end stays turned as it is. Answers with how far it is from there still, in
    /// metres, as a limb is only so long. One undo step. The nodes stay so, in the scene and in the game, as far as no
    /// animation moves them. Find the nodes by `query` with the component Name.
    Reach {
        id: Id,
        /// In the world.
        to: [f32; 3],
    },
    /// Have a model stand as a pose does: one from a file, a moment of one of its animations, or as its own file has it. For
    /// one of its nodes, only what is from there down, such as a hand or the head. Also in a mirror, by the names of the
    /// bones: a hand that is named takes then what the other one does in the pose. One undo step.
    UsePose {
        id: Id,
        from: PoseFrom,
        #[serde(default)]
        mirrored: bool,
        /// How much of the way there, from 0 to 1.
        #[serde(default = "whole")]
        amount: f32,
    },
    /// Write how a model stands to a pose file: all of its nodes that are elsewhere than its own file has them. For one of its
    /// nodes, only those from there down. Another model with nodes of these names can take it too.
    SavePose {
        id: Id,
        /// In the project, such as "poses/wave.pose.json".
        file: String,
    },
    /// Show nodes of a model elsewhere than its file has them, wherever it stands in the scene: for a program such as Blender
    /// in which they are just being moved. That lasts until the next `live` for this model or a new version of its file.
    /// It is no edit: undo and `save` don't know of it. What the scene places itself stays there, and in a running game
    /// also bodies that are Dynamic and what the game has moved. A name that is not in the file is left out.
    Live {
        /// As a `Model` names it, such as "models/tree.glb".
        model: String,
        /// By their names in the file. The others are where the file has them.
        nodes: BTreeMap<String, Place>,
    },
    /// List the animation graphs that entities use, by file, with what is wrong with each, and where. One that is wrong
    /// goes on as it was before, or does nothing.
    Graphs {},
    /// List the behaviours that entities use, by file, with what is wrong with each, and where. What one of them thinks just
    /// now is in the component Thoughts of its entity.
    Behaviours {},
    /// List the cells of a large world: of a `Cells` only those near to the camera are there, and `query` finds nothing in the
    /// others. Look from a place while editing (`look`, `cast`, `screenshot` with `from`), and those around it are.
    /// `get`, `set` and the other edits reach every entity by its id, there or not.
    Cells {},
    /// List the project's material files, with who uses each and what is wrong with it. With them comes the JSON schema of
    /// such a file, and its default: write one, and name it in the `Material` of a Shape, a Model or a part of a Model.
    Materials {
        /// Also say what the materials in the file of this entity's Model are called.
        #[serde(default)]
        id: Option<Id>,
        /// Also say all that this one holds, such as "materials/brick.material.json", with the defaults it leaves out.
        #[serde(default)]
        file: Option<String>,
    },
    /// Change a material file, or make one where there is none. It is written at once, and shows wherever it is used. One
    /// undo step, which puts the file back. Refused with the reason if the file would then be wrong. Not in a batch, and
    /// only while the scene is being edited.
    SetMaterial {
        /// By its path in `assets/`, such as "materials/brick.material.json".
        file: String,
        /// Such as "roughness" or "pictures.color". Empty: all of it.
        #[serde(default)]
        path: String,
        /// Null takes out what is there, for its default.
        value: Value,
    },
    /// List the project's effect files (particles: sparks, dust, smoke, fire, trails), with who uses each and what is wrong
    /// with it, and the effects that play now. With them comes the JSON schema of such a file and its default: write one, and
    /// name it in the `Effect` of an entity, or play it once with `burst`.
    Effects {},
    /// Play an effect file once, as for a hit: at a place, along a direction. Nothing in the game depends on it. Only while
    /// the game runs or is paused.
    Burst {
        /// Its path in `assets/`, such as "effects/sparks.effect.json".
        file: String,
        at: [f32; 3],
        /// Where the effect's own Y goes. None: up.
        #[serde(default = "up")]
        direction: [f32; 3],
    },
    /// List the project's sound files, with who uses each and what is wrong with it; what plays now, how loud each is at the
    /// ear of the scene's camera and whether a wall is between; and the volumes that were set. This is how to hear without
    /// ears: an engine without a window never plays aloud.
    Sounds {},
    /// Play a sound file once, as for a hit: at a place, or without one everywhere alike. Only while the game runs or is
    /// paused. What stays is a `Sound` of an entity.
    PlaySound {
        /// Its path in `assets/`, such as "sounds/hit.wav": WAV, OGG (Vorbis) or FLAC.
        file: String,
        #[serde(default)]
        at: Option<[f32; 3]>,
        /// Fields of a `Sound`, such as {"volume": 0.5, "chance": 0.1}. What is left out has its default. And in `by` the id
        /// of who makes it, so that those with `Senses` hear that one.
        #[serde(default)]
        with: Value,
    },
    /// Make a bus louder or quieter, as a player does in a menu, from 0 for silence to 1. It stays until the game ends.
    SetVolume { bus: Bus, volume: f32 },
    /// Write what is to be heard from now on into a WAV file, tick by tick, in place of the one written before. Without a
    /// path that ends, and the file is whole. Only for an engine without a window.
    RecordSound {
        #[serde(default)]
        path: Option<PathBuf>,
    },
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
    ///
    /// To put a scene file into this scene, give the entity the component Instance: the file's path in the project, such
    /// as {"Instance": "scenes/tree.bsn"}. What is in the file appears below the entity, as often as you do it, and
    /// follows every change of the file. Find it with `query` or `look`; its ids are large and lasting. You can set,
    /// insert and remove components there and put entities below: this scene keeps only those differences.
    ///
    /// A glTF file in the project's assets directory goes in the same way, by the component Model, such as
    /// {"Model": "models/tree.glb"}. Its nodes are the entities, with the components they were given in Blender.
    Spawn {
        #[serde(default)]
        components: Components,
        #[serde(default)]
        parent: Option<Id>,
    },
    /// Delete an entity and its children. Can be undone. What an instance or a model brings can't be deleted one by
    /// one while editing: change its own file for that, or set its Visibility to "Hidden" here.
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
    /// Set parameters of an entity's AnimationGraph by name, such as {"speed": 2}. The others stay as they are. What it
    /// plays then is in its AnimationState. Can be undone.
    Animate {
        id: Id,
        parameters: BTreeMap<String, f32>,
    },
    /// Shape or paint the ground of a Terrain with a round brush, strongest in its middle and nothing at its rim. The brush
    /// goes once along the line through `along`, or is put down once if that is one place. The ground stays between
    /// the Terrain's `depth` below it and what its `height` leaves above. A Terrain that names no picture yet gets one, such
    /// as "terrain/heights.png", and with it a `depth` of a quarter of its `height` if it had none. The pictures are
    /// written when the scene is saved, and not before. One undo step. Not in a batch, and only while the scene is being
    /// edited. `cast` from above tells the height and the slope of a place.
    Sculpt {
        id: Id,
        brush: Brush,
        /// Places in the world, as `pick` and `cast` answer them. How high they are does not matter.
        along: Vec<[f32; 3]>,
        /// In metres.
        radius: f32,
        /// In the middle of the brush: metres for raise and lower; for the others how much of the way they go, up to 1.
        strength: f32,
    },
    /// Cut a `Terrain` into so many tiles to a side, each a `Terrain` in a cell of a new `Cells`, so that only those near the
    /// camera are there: for land too large to be there at once. What scatters on it does so on every tile, and all else
    /// below it stands in the cells. A tile knows the ones beside it by the names of their `heights`, such as
    /// "hills_3_-2.png"; `sculpt` goes over their borders. The pictures of the tiles are written when the scene is saved.
    /// Answers with the id of the `Cells`. One undo step. Only while the scene is being edited.
    SplitTerrain {
        id: Id,
        /// From 2 to 64. A tile is a square of whole metres.
        across: u32,
    },
    /// Take back what this scene changed on an entity that an instance or a model brings: it is again as its own file has
    /// it. `get` says which components that are, in `changed`. Can be undone.
    Revert {
        id: Id,
        /// None: all of them.
        #[serde(default)]
        components: Vec<String>,
    },
    /// Move an entity under another, or to the top with no parent. Its local Transform stays. Can be undone. What an
    /// instance or a model brings stays where its own file has it while editing.
    Reparent {
        id: Id,
        #[serde(default)]
        parent: Option<Id>,
    },
    /// Do several edits as one: all of them or, if one fails, none; one undo step. Takes spawn, despawn, insert, remove,
    /// set, animate, revert and reparent.
    Batch { edits: Vec<Command> },
    /// Take back the last edit.
    Undo {},
    /// Do the last undone edit again.
    Redo {},

    /// Run the game from the scene as it is now, or go on after a pause. The first tick waits until the scripts are built.
    Play {},
    /// Hold the simulation. The world stays as it is. From a scene being edited, start the game held before its first tick,
    /// so that a playtest with `step` always begins the same.
    Pause {},
    /// While paused, run exactly this many fixed ticks. Waits until the scripts are built.
    Step { ticks: u32 },
    /// Play as a person would: what is held down from the next tick on, until the next `hold`. Empty lets go of
    /// everything. Together with `step` a playtest gives the same result every time.
    Hold {
        /// Key names such as "KeyW", "Space", "ShiftLeft", "ArrowUp".
        #[serde(default)]
        keys: Vec<String>,
        #[serde(default)]
        buttons: Vec<PointerButton>,
        /// How far the pointer moves each tick, in pixels right and down.
        #[serde(default)]
        pointer: [f32; 2],
        /// The project's actions by name, whatever keys they are on: {"jump": 1, "move": [0, 1]}. One held here ignores
        /// its inputs, also when it is held at 0.
        #[serde(default)]
        actions: BTreeMap<String, Amount>,
    },
    /// What the player can do, by name: the project's contexts and actions with their inputs, and their values in the last
    /// tick. They are data in the project's input.json, {"contexts": [...]} as in the answer. Edit that file to change
    /// them; a change is taken over at once, also while the game runs.
    Actions {},
    /// Turn a context of input.json on or off, until the game ends. With several on, an input goes to the one with the
    /// highest priority that has an action for it.
    UseContext { name: String, active: bool },
    /// Ask the language model that speaks for an entity with a Persona. It answers in its Dialogue, word by word, over the
    /// ticks to come; then the entity emits "answered" with the text, "chose" with the choice, or "speechless" with why.
    /// Nothing waits for it: use questions with wait before a step that needs the answer. Only while the game runs or is
    /// paused.
    Ask { id: Id, question: Ask },
    /// Tell which model the project's mind.json names, where the answers come from, and which questions are open.
    Questions {
        /// Until the model has answered all of them. They are heard in the next tick.
        #[serde(default)]
        wait: bool,
    },
    /// Have a model made from words or a picture, by a program on this machine that the person who owns it named; nothing
    /// is fetched and nothing paid. It takes from seconds to minutes, in the background: use models_made to learn when it
    /// is there. It goes through the cooker, and a file beside it, .licence.txt, says how it was made and what may be done
    /// with it.
    MakeModel {
        /// Where it goes, by its path in the project's assets, such as "models/crate.glb". There is no such file yet.
        file: String,
        /// What it is. May be empty where the image says it all.
        #[serde(default)]
        text: String,
        /// A picture of it, by its path in the project's directory, such as "assets/sketches/crate.png".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image: Option<String>,
    },
    /// Tell who makes models here, and what became of those that make_model asked for since the engine was started.
    ModelsMade {
        /// Until none is under way any more, but for a minute at most: then ask again.
        #[serde(default)]
        wait: bool,
    },
    /// Stop the making of a model, or forget one that failed or is done. No file is deleted.
    StopMaking { file: String },
    /// Say where the answers of the games to come are from: "model", {"record": "talk.answers.jsonl"}, which is the model
    /// too and writes down what it says and in which tick, or {"recorded": "talk.answers.jsonl"}, which needs no model
    /// and has a playtest repeat to the tick.
    UseAnswers { from: Answers },
    /// Tell what a player sees of the game's interface: its boxes with their places and words, the menu that is open and
    /// what has the focus. While editing: those of the box that is selected.
    Interface {},
    /// Press a button of the interface, as a player would who sees it: one that is hidden, not enabled or behind a menu
    /// can't be pressed. Only while the game runs or is paused.
    Press { id: Id },
    /// Choose the language of the game's words, by the name of its file in `locales/`, such as "de". It is the player's own
    /// setting, kept in language.user.json for every game after, and in no saved game. In a game that is recorded or
    /// replayed it lasts until that ends.
    UseLanguage {
        /// None: that of the system.
        #[serde(default)]
        language: Option<String>,
    },
    /// The player's own inputs for an action, instead of those in input.json. Kept in input.user.json, for every game after.
    Rebind {
        action: String,
        /// None: back to those in input.json.
        #[serde(default)]
        bindings: Option<Vec<Binding>>,
    },
    /// Emit a signal of an entity, as its script could. Those that its Connections name are called at the end of the next
    /// tick. Only while the game runs or is paused.
    Emit {
        id: Id,
        signal: String,
        /// Any JSON.
        #[serde(default)]
        data: Value,
    },
    /// Keep the running game under a name: all in it that is otherwise than in its scene, also in cells that are away, with
    /// the velocities of bodies, and what each script gives in `saving(self)`. It is a file in the project's `saves/`, or
    /// for a finished game in the player's own directory. One of the same name is replaced.
    SaveGame {
        name: String,
        /// Any JSON for a menu to show, such as {"level": 2}. `saved_games` gives it back.
        #[serde(default)]
        about: Value,
    },
    /// Go on from a saved game of the open scene, in the mode the game is in; from a scene being edited, held before the next
    /// tick. Scripts start anew, and those that gave something get it back in `loading(self, data)` before that tick. `stop`
    /// puts the scene back as ever.
    LoadGame { name: String },
    /// Delete a saved game.
    DeleteGame { name: String },
    /// List the saved games, the newest first.
    SavedGames {},
    /// Start the game held before its first tick, as `pause` does, and write down all that goes into it until it ends: keys,
    /// pointer, gamepads, and the commands of others. `replay` plays it again. The scene has to be saved. Saved games are
    /// kept apart from the player's own until then.
    Record {
        /// The file, such as "bug.replay.jsonl".
        path: PathBuf,
    },
    /// Play a recorded game again from its first tick, as fast as it goes, and hold it after its last. Answers whether every
    /// entity is then as it was: a way to find what a change broke. Look around then, or `stop`.
    Replay {
        path: PathBuf,
        /// Play it at its own pace for a person to look at instead, and answer at once. How it ended is in the log.
        #[serde(default)]
        watch: bool,
    },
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
    /// Turn the editor's view to these entities, near enough to fill it. The scene's own cameras stay where they are.
    /// Fails in a headless engine, which has no such view: `look` and `screenshot` take a viewpoint instead.
    Focus { ids: Vec<Id> },
    /// Choose what dragging in the view does.
    UseTool { tool: Tool },
    /// Have the gizmo go in steps, to fit things together by hand.
    UseSteps { steps: Steps },
    /// Look through a camera of the scene in the editor's view, to place it: whatever moves the view then moves the camera, and
    /// each drag is one undo step. The view goes back to where it was with no camera. Not for a headless engine: there
    /// `frame` places a camera, and `screenshot` and `look` take the camera to look through.
    UseCamera {
        #[serde(default)]
        id: Option<Id>,
        /// Width by height of the picture that is meant, such as 2.39: all of it is then in the view, which marks its edges.
        /// None: the view's own.
        #[serde(default)]
        ratio: Option<f32>,
    },
    /// Put a camera of the scene where it has these entities in its picture, by the kind of shot. Its Lens stays. Answers
    /// with how far away it is, and what stands between, if anything does. One undo step.
    Frame {
        /// An entity with a Camera3d.
        id: Id,
        /// What is to be seen, all of it together. The first one's front, its -Z, is where the angles count from.
        on: Vec<Id>,
        #[serde(default)]
        shot: Shot,
        /// In degrees: 0 from the front, 90 from its right side, 180 from behind, -90 from its left side.
        #[serde(default)]
        around: f32,
        /// In degrees: how far from above it looks down, or from below up.
        #[serde(default)]
        above: f32,
        /// From behind the shoulder of this one, who is then at the edge of the picture. `shot` and the angles don't count.
        #[serde(default)]
        over: Option<Id>,
    },
    /// Move a piece of a kit so that two Sockets meet, each looking into the other. The piece is all that the Instance or Model
    /// brings, or what the Socket is below. One undo step.
    Join {
        /// A Socket of the piece that moves, or the piece: then the two free Sockets of one kind that are nearest.
        id: Id,
        /// A Socket of the piece that stays, or the piece.
        to: Id,
    },
    /// Put entities down, or up, onto what is below them: a table onto the floor, a lamp onto the table. They stay together as
    /// they are to each other. One undo step.
    PutDown { ids: Vec<Id> },
    /// Make a scene file of these entities, with all below them, and put an Instance of it in their place: a house from the
    /// pieces of a kit, to be used again. Signals and other references from outside go to them as before. Answers with
    /// the id of the Instance. One undo step, which leaves the file.
    Pack {
        ids: Vec<Id>,
        /// A new file in the project, such as "scenes/house.bsn".
        file: String,
    },
    /// Choose what the person's brush does, and with it the tool `sculpt`. To shape the ground yourself, `sculpt`.
    UseBrush {
        brush: Brush,
        /// In metres.
        radius: f32,
        /// In a second under the pointer: metres for raise and lower; for the others how fast, up to 1.
        strength: f32,
    },
    /// What is seen at a point of the view, in pixels from its top left: the entity, and where in the world its surface is
    /// hit, to put something there. Where no entity is, the ground: the plane at height 0. Nothing for the sky.
    Pick { x: f32, y: f32 },
    /// Say in words what a picture would show: the entities in view, nearest first, with their place in the picture.
    /// Cheaper than a screenshot.
    Look {
        #[serde(default)]
        from: Option<Viewpoint>,
        /// Through this camera of the scene, in place of the one that shows the game.
        #[serde(default)]
        camera: Option<Id>,
    },
    /// Find what a straight line from a point hits first: to measure, to place things on the ground, to test a line of
    /// sight.
    Cast {
        from: [f32; 3],
        /// Any length but zero.
        direction: [f32; 3],
    },
    /// List the navmeshes, each an entity with the component Navmesh, with how much ground they have and which NavLinks don't
    /// reach it. Waits until all are made.
    Navmeshes {},
    /// Find the way that a walker would take between two places on the ground of a navmesh. Waits until all are made.
    Path {
        from: [f32; 3],
        to: [f32; 3],
        /// None: the first that has ground at `from`.
        #[serde(default)]
        navmesh: Option<Id>,
    },
    /// Save a picture as a PNG: what the scene's camera sees, or the view from any other place. Answers once the file is
    /// written.
    Screenshot {
        path: PathBuf,
        #[serde(default)]
        from: Option<Viewpoint>,
        /// Through this camera of the scene, in place of the one that shows the game.
        #[serde(default)]
        camera: Option<Id>,
    },
    /// See how something moves: run the paused game on, as `step` does, and film one entity with all below it, such as a
    /// character with its clothes and hair, from places that stand still. Writes a directory:
    ///
    /// - `side/0000.png` and so on for each view: the figure alone, on nothing (alpha 0), in the light of the scene, as it is
    ///   at the end of each `every`th tick; and `side/scene.png`, the scene from there without it.
    /// - `film.json`: for each of these pictures the tick, and where the entity and every bone below it are in the world,
    ///   as [x, y, z, then the rotation x, y, z, w]; and for each view `clip_from_world`, to find a place in a picture.
    /// - `bones.json`: the same for every tick, without pictures, to measure what a picture is too rare for: whether a
    ///   foot that stands on the ground slides.
    ///
    /// `with` plays meanwhile, so one command films a walk with a turn:
    /// {"do": "film", "id": 7, "path": "films/turn", "ticks": 120, "with": [{"ticks": 60, "actions": {"move": [0, 1]}},
    /// {"ticks": 60, "actions": {"move": [0, -1]}}]}. With `views` [] it writes only where the bones are, for which no GPU
    /// is needed. `pause` first; the game stays paused after it.
    Film {
        id: Id,
        /// The directory. What an earlier film left there is replaced.
        path: PathBuf,
        ticks: u32,
        /// A picture after so many ticks: 4 makes 15 a second.
        #[serde(default = "four")]
        every: u32,
        /// "side", "front", "back", "top" or "three_quarter", as the figure looks when it begins; these are drawn without
        /// perspective, just wide enough for the whole way. Or an eye and what it looks at.
        #[serde(default = "side_and_front")]
        views: Vec<View>,
        /// Of the pictures, in pixels.
        #[serde(default = "small")]
        size: [u32; 2],
        /// What is held meanwhile, one after the other, in place of the last `hold`; after these nothing is.
        #[serde(default)]
        with: Vec<Span>,
    },
    /// Have a small picture made of a file of the project, a scene, a model or a material, to see what is in it. A material
    /// is drawn on a sphere a metre wide. The open scene is not touched: a process of its own draws it, one after the
    /// other, which takes a few seconds. Answers with the path of the PNG, which is kept in the project's .locus until the
    /// file changes.
    Preview {
        /// Its path in the project, such as "assets/models/tree.glb" or "scenes/main.bsn".
        file: String,
    },
    /// End the engine process.
    Quit {},
}

fn up() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

fn four() -> u32 {
    4
}

fn side_and_front() -> Vec<View> {
    vec![View::Named(Side::Side), View::Named(Side::Front)]
}

fn small() -> [u32; 2] {
    [640, 360]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// Where a pose comes from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PoseFrom {
    /// The model's own file.
    Rest,
    /// A file of the project that `save_pose` wrote, such as "poses/wave.pose.json".
    File(String),
    /// Past its end, its last pose.
    Animation {
        name: String,
        #[serde(default)]
        seconds: f32,
    },
}

fn whole() -> f32 {
    1.0
}

/// Where a node is, as its file says it: below its parent, and in glTF's axes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub translation: [f32; 3],
    /// A quaternion: x, y, z, w.
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

/// What `sculpt` does to the ground.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Brush {
    Raise,
    Lower,
    /// Evens out what is small beside the brush.
    Smooth,
    /// Towards one height.
    Flatten {
        /// In the world. None: that of the ground at the first place.
        #[serde(default)]
        height: Option<f32>,
    },
    /// Puts one of the Terrain's surfaces in the place of the others.
    Paint {
        /// 0 is the first.
        surface: u8,
    },
}

/// What a language model is asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    pub text: String,
    /// Who says it, such as "player": then it is a line of the Dialogue. Without, it is an instruction that nobody hears.
    #[serde(default)]
    pub by: String,
    /// Two or more, and it answers with one of them and says nothing.
    #[serde(default)]
    pub choices: Vec<String>,
    /// It gets a picture of what is before its eyes: along its -Z, from where its Senses have them.
    #[serde(default)]
    pub sees: bool,
    /// About so many at most.
    #[serde(default = "most_words")]
    pub words: u32,
}

fn most_words() -> u32 {
    40
}

/// Where the answers of a language model come from. The files are in the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Answers {
    #[default]
    Model,
    /// From the model, and they are written down.
    Record(String),
    /// From such a file, in the same ticks.
    Recorded(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Questions {
    /// None: there is no mind.json, and every question fails.
    pub model: Option<String>,
    /// What is wrong with mind.json.
    pub error: Option<String>,
    pub answers: Answers,
    /// The oldest first.
    pub open: Vec<Open>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModelsMade {
    /// None: there is nothing that makes models, and `error` says why.
    pub maker: Option<String>,
    pub error: Option<String>,
    /// In the order they were asked for.
    pub models: Vec<Made>,
}

/// A model that was asked for by words or a picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Made {
    pub file: String,
    pub text: String,
    pub image: Option<String>,
    pub state: MadeState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MadeState {
    /// For those before it: they are made one after the other.
    Waiting,
    Working,
    /// It is gone from the list as soon as it has stopped.
    Stopping,
    Done,
    /// Why.
    Failed(String),
}

impl MadeState {
    /// Whether something is still to come of it.
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Waiting | Self::Working | Self::Stopping)
    }
}

/// A question that has no whole answer yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Open {
    pub id: Id,
    pub text: String,
    /// As much as was heard.
    pub answer: String,
    /// Since it was asked.
    pub ticks: u64,
}

/// A place to look from, without moving any camera of the scene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Viewpoint {
    pub eye: [f32; 3],
    /// The point in the middle of the picture.
    pub at: [f32; 3],
}

/// From where a film is taken.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum View {
    Named(Side),
    From(Viewpoint),
}

/// The side of a figure that is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Its right one, so that it looks to the right of the picture.
    Side,
    Front,
    Back,
    /// It looks up in the picture.
    Top,
    /// Its front and its right side, a little from above.
    ThreeQuarter,
}

/// Actions that are held for some ticks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub ticks: u32,
    /// As in `hold`: {"move": [0, 1]}.
    #[serde(default)]
    pub actions: BTreeMap<String, Amount>,
}

/// An animation in a model's file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Animation {
    pub name: String,
    pub seconds: f32,
}

/// An entity in view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Seen {
    pub id: Id,
    pub name: Option<String>,
    /// Left, top, right and bottom in pixels, cut at the picture's edges.
    pub rect: [f32; 4],
    /// Metres from the eye to its middle.
    pub distance: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Hit {
    pub id: Id,
    pub point: [f32; 3],
    /// Which way the surface faces there.
    pub normal: [f32; 3],
    pub distance: f32,
}

/// Where walkers of one size can go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Navmesh {
    /// The entity with the component.
    pub id: Id,
    pub polygons: u32,
    /// Square metres of ground, seen from above.
    pub area: f32,
    /// The NavLinks that begin or end in its box.
    pub links: Vec<NavmeshLink>,
    /// Why some of it could not be made.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NavmeshLink {
    pub id: Id,
    /// Why nobody can use it.
    pub error: Option<String>,
}

/// A way over a navmesh.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Path {
    /// Whether it leads there. If not, it ends as near as one can get.
    pub arrives: bool,
    /// How long it is.
    pub metres: f32,
    /// Straight from each to the next.
    pub points: Vec<PathPoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PathPoint {
    pub point: [f32; 3],
    /// The entity whose NavLink leads from here to the next point.
    pub link: Option<Id>,
}

/// What is at a point of the view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Picked {
    /// None: the ground, with no entity there.
    pub id: Option<Id>,
    pub point: [f32; 3],
    /// Which way the surface faces there.
    pub normal: [f32; 3],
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
    /// The joints of the chosen model: a drag of one bends its limb, and the gizmo turns the one that is chosen.
    Pose,
    /// No gizmo: a drag on a Terrain moves the brush of `use_brush` over it.
    Sculpt,
}

/// The steps in which the gizmo goes, each 0 for none.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Steps {
    /// For moving, counted from where the drag began.
    pub metres: f32,
    pub degrees: f32,
    /// For scaling, such as 0.1.
    pub scale: f32,
    /// Whether a piece that is moved with a free Socket near to another's jumps to it.
    pub sockets: bool,
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            metres: 0.0,
            degrees: 0.0,
            scale: 0.0,
            sockets: true,
        }
    }
}

/// Which camera the view looks through, as `use_camera` takes it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Through {
    pub id: Id,
    pub ratio: Option<f32>,
}

/// How much of what it is about a picture shows, named as in film.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Shot {
    /// All of it, small, with much around it.
    Wide,
    /// All of it, from head to foot.
    #[default]
    Full,
    /// The upper half.
    Medium,
    /// The uppermost fifth: a face.
    CloseUp,
}

/// Where `frame` put a camera.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Framed {
    /// To the middle of the picture, in metres.
    pub distance: f32,
    /// The entity that stands between, first from the camera.
    pub hidden_by: Option<Id>,
}

/// The person's brush, as `use_brush` takes it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stroke {
    pub brush: Brush,
    pub radius: f32,
    pub strength: f32,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            brush: Brush::Raise,
            radius: 10.0,
            strength: 5.0,
        }
    }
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
    pub brush: Stroke,
    pub steps: Steps,
    /// The camera that the editor's view looks through.
    pub through: Option<Through>,
    /// Whether the project may build and start things. One that came from elsewhere may not, until a person allows it: none
    /// of its scripts runs, and no language model.
    pub trusted: bool,
}

/// How much of an action there is: one number for a button (1 is down) or an axis, right and up for a 2D axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Amount {
    One(f32),
    Two([f32; 2]),
}

/// Actions that are on and off together, such as those of walking, of driving, of a menu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub name: String,
    /// Higher ones get the inputs first.
    #[serde(default)]
    pub priority: u32,
    /// Whether a game starts with it on.
    #[serde(default = "yes")]
    pub active: bool,
    pub actions: Vec<Action>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Action {
    /// No other action of the project has it.
    pub name: String,
    pub kind: ActionKind,
    /// They add up.
    #[serde(default)]
    pub bindings: Vec<Binding>,
    /// Of the sum. On a 2D axis it also keeps a diagonal of two keys from being longer than a straight line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dead_zone: Option<DeadZone>,
    /// The power the value is raised to, after the dead zone: 2 makes small motions finer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<f32>,
    /// Leaves its inputs to other actions too. Else they get none of what this one uses.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shares: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// Down or up. Down is half the way of an input that has a way.
    Button,
    Axis,
    /// Right and up.
    Axis2,
}

/// An input that an action listens to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    /// A key as in `hold`; "MouseLeft", "MouseMiddle", "MouseRight"; "MouseX", "MouseY" (pixels right and down in a tick),
    /// "WheelX", "WheelY"; "TouchStickX", "TouchStickY" (a finger on the left half of the screen, as far as it is right and
    /// up of where it went down), "TouchTurnX", "TouchTurnY" (the motion of one on the right half, as "MouseX"), "TouchTap"
    /// (a short touch of the right half); or "Gamepad" and one of its buttons or sticks, such as "GamepadSouth", "GamepadDPadUp",
    /// "GamepadRightTrigger2", "GamepadLeftStickX".
    pub input: String,
    /// What it gives when it is fully down, right and up: [0, 1] for "KeyW" to walk on, [-1, 0] for "KeyA". An axis has
    /// only the first number. Also turns an input round and scales it.
    #[serde(default = "rightward")]
    pub to: [f32; 2],
    /// Of this input alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dead_zone: Option<DeadZone>,
}

fn rightward() -> [f32; 2] {
    [1.0, 0.0]
}

/// Values up to `lower` count as 0, those from `upper` on as 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DeadZone {
    pub lower: f32,
    pub upper: f32,
    /// For each axis of a 2D axis alone, not for its length.
    pub each_axis: bool,
}

impl Default for DeadZone {
    fn default() -> Self {
        Self {
            lower: 0.2,
            upper: 1.0,
            each_axis: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Actions {
    /// As in input.json, with `active` as it is now.
    pub contexts: Vec<Context>,
    /// The player's own inputs, by action.
    pub rebound: BTreeMap<String, Vec<Binding>>,
    /// Of every action, in the last tick.
    pub values: BTreeMap<String, Amount>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Entity {
    pub id: Id,
    pub parent: Option<Id>,
    /// Its Name component, if it has one.
    pub name: Option<String>,
    pub components: Components,
    /// The components that an entity of an instance or a model has otherwise than its file, or no longer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Type {
    /// The name commands take.
    pub name: String,
    pub schema: Value,
    pub default: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScriptState {
    /// Built; it runs from the next tick on, if a game does.
    Ready,
    /// With an error: that of a newer version, which could not take its place.
    Running,
    /// It could not start, or a tick of it failed. The next change of the file gives it another chance.
    Failed,
}

/// An animation graph's or a behaviour's file that entities use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DataFile {
    /// By its path in the project.
    pub file: String,
    /// Those whose component names it.
    pub entities: Vec<Id>,
    /// The names in it that a component may give something of its own for, by the component's field, each with what it is
    /// without: {"values": {"health": 100}}.
    pub names: BTreeMap<String, Components>,
    /// What is wrong with it as it is on the disk, or what one of the entities does not have.
    pub error: Option<ScriptError>,
}

/// A part of a large world, in the answer to `cells`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Cell {
    /// The entity with the `Cells`.
    pub cells: Id,
    /// Its middle is the size of a cell times these from there.
    pub x: i32,
    pub z: i32,
    /// Its own entity, with what is in it below.
    pub id: Id,
    /// How many are in it. Of what a scene or a model brings only what was changed counts.
    pub entities: u32,
    pub here: bool,
    /// Whether it is otherwise than in its file. While the game runs none is.
    pub unsaved: bool,
}

/// The answer to `materials`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Materials {
    pub files: Vec<Material>,
    /// What the file of the Model that was asked about calls its own, for the `named` of a `Material`.
    pub named: Vec<String>,
    /// All that the file asked about holds. None if it can't be read, and then its `error` says why.
    pub value: Option<Value>,
    /// That of a material file.
    pub schema: Value,
    pub default: Value,
}

/// A material file of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Material {
    /// By its path in `assets/`, as a `Material` names it.
    pub file: String,
    /// Those whose Material component names it.
    pub entities: Vec<Id>,
    /// What is wrong with it as it is on the disk.
    pub error: Option<ScriptError>,
}

/// What has a volume of its own. All holds the others.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Bus {
    All,
    Music,
    Effects,
    Voices,
}

/// The answer to `sounds`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sounds {
    pub files: Vec<SoundFile>,
    pub playing: Vec<PlayingSound>,
    /// Those that were set in this game. The others are 1.
    pub volumes: BTreeMap<Bus, f32>,
}

/// A sound file of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SoundFile {
    /// By its path in `assets/`, as a `Sound` names it.
    pub file: String,
    pub seconds: Option<f32>,
    /// Those whose Sound component names it.
    pub entities: Vec<Id>,
    /// Why it can't be played.
    pub error: Option<String>,
}

/// A sound that plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlayingSound {
    /// That of the entity with the `Sound`. None: one of `play_sound`.
    pub id: Option<Id>,
    pub file: String,
    /// None: everywhere alike.
    pub at: Option<[f32; 3]>,
    /// How far into the file it is.
    pub seconds: f32,
    pub looped: bool,
    pub pitch: f32,
    /// At the ear, from 0 to 1, by its volume, its distance and the walls. The buses' volumes come on top.
    pub loudness: f32,
    pub behind_wall: bool,
}

/// The answer to `effects`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Effects {
    pub files: Vec<EffectFile>,
    pub playing: Vec<Playing>,
    /// That of an effect file.
    pub schema: Value,
    pub default: Value,
    /// What one of its `parts` has that leaves everything out.
    pub part: Value,
}

/// An effect file of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EffectFile {
    /// By its path in `assets/`, as an `Effect` names it.
    pub file: String,
    /// Those whose Effect component names it.
    pub entities: Vec<Id>,
    /// What is wrong with it as it is on the disk.
    pub error: Option<ScriptError>,
}

/// An effect that plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Playing {
    /// That of the entity with the `Effect`. None: a `burst`.
    pub id: Option<Id>,
    pub file: String,
    pub at: [f32; 3],
    /// Since it began.
    pub seconds: f32,
    /// New particles come. When not, the last ones are on their way.
    pub flows: bool,
}

/// Why a script, a graph, a material or an effect is not used, and where in its file, counted from 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptError {
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub text: String,
}

/// A script file that entities use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Script {
    /// By its path in the project.
    pub file: String,
    /// The file that `error` is in, when it is not this one but one that it imports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// Those whose Script component names it.
    pub entities: Vec<Id>,
    pub state: ScriptState,
    pub error: Option<ScriptError>,
}

/// A function that is called on `target` when `from` emits a signal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Connection {
    pub from: Id,
    pub signal: String,
    pub target: Id,
    pub function: String,
    /// Why it can't be called.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "is", content = "value", rename_all = "snake_case")]
pub enum Reply {
    Done,
    Status(Status),
    Types(Vec<Type>),
    Scripts(Vec<Script>),
    Connections(Vec<Connection>),
    Animations(Vec<Animation>),
    Graphs(Vec<DataFile>),
    Behaviours(Vec<DataFile>),
    Materials(Materials),
    Effects(Effects),
    Cells(Vec<Cell>),
    Sounds(Sounds),
    Entities(Vec<Entity>),
    Entity(Entity),
    Spawned(Id),
    Picked(Option<Picked>),
    /// One reply an edit, in order.
    Batch(Vec<Reply>),
    Seen(Vec<Seen>),
    Hit(Option<Hit>),
    Navmeshes(Vec<Navmesh>),
    Path(Path),
    Actions(Actions),
    Questions(Questions),
    ModelsMade(ModelsMade),
    Interface(Interface),
    /// How far the end of a limb is from where it was to go, in metres.
    Reached(f32),
    Framed(Framed),
    /// The path of a picture.
    Picture(PathBuf),
    SavedGames(Vec<SavedGame>),
    Replayed(Replayed),
}

/// What a player sees of the game's interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Interface {
    /// Each before those in it, and later ones over earlier ones.
    pub boxes: Vec<ShownBox>,
    /// The entity of the menu that is open, which has all keys and clicks.
    pub menu: Option<Id>,
    /// What Enter or the lower button of a gamepad presses, or the pointer is over.
    pub focus: Option<Id>,
    /// The one that is spoken, by its file in `locales/`.
    pub language: Option<String>,
    pub languages: Vec<String>,
    /// Messages that a language lacks, and what is wrong with its file.
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShownBox {
    pub id: Id,
    pub name: Option<String>,
    /// Its left, top, right and bottom edge in the view, in pixels, as `pick` and pictures count them.
    pub rect: [f32; 4],
    /// The words of its Label, as they are shown.
    pub text: Option<String>,
    /// Whether it is a button or a slider that the player can use now.
    pub can_press: bool,
    /// Of a switch.
    pub on: Option<bool>,
    /// Of a slider.
    pub value: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedGame {
    pub name: String,
    /// When it was saved, in seconds since 1970; 0 in a game that is recorded or replayed.
    pub time: u64,
    /// How far the game was, in ticks.
    pub tick: u64,
    /// Its scene, by its path in the project.
    pub scene: Option<String>,
    /// What was given with it.
    pub about: Value,
    /// Why it can't be loaded.
    pub error: Option<String>,
}

/// How a replay ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Replayed {
    pub ticks: u64,
    /// Whether all is as it was when it was recorded. None: its file has no end, as after a crash.
    pub same: Option<bool>,
    /// The entities that are otherwise.
    pub differs: Vec<Id>,
}

/// Why a command did nothing. A failed command never leaves a half-made change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[serde(tag = "error", content = "detail", rename_all = "snake_case")]
pub enum CommandError {
    #[error("there is no entity {}", .0.0)]
    NoEntity(Id),
    /// `close` holds the most alike names there are, for a caller that misspelt it.
    #[error("there is no component type {name:?} that can be edited; close to it: {close:?}")]
    NoType { name: String, close: Vec<String> },
    #[error("the entity has no {0}")]
    NoComponent(String),
    #[error("the value does not fit: {0}")]
    BadValue(String),
    #[error("edit {index} of the batch: {error}")]
    InBatch {
        index: usize,
        error: Box<CommandError>,
    },
    #[error("{0} can't be part of a batch")]
    NotAnEdit(String),
    #[error("an entity can't be moved under itself or its own child")]
    ParentLoop,
    /// The change would take more than a difference to that file, a scene or a model, can say.
    #[error(
        "it is part of {scene}, which entity {} shows: change that file to delete or move it or to change its \
         Instance or Model; here its components can be changed, and Visibility \"Hidden\" hides it", .instance.0
    )]
    PartOfScene { instance: Id, scene: String },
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
    /// Edits of one client that follow each other with the same number are one undo step: a drag in the inspector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gesture: Option<u64>,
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
