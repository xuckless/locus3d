//! An engine without a GPU, driven by commands the way the socket does it, in a time that only the frames move.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::gizmos::transform_gizmo::TransformGizmoCamera;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::mouse::{MouseButtonInput, MouseMotion};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use locus_engine::edit::Gesture;
use locus_engine::execute::{Answer, Inbox};
use locus_engine::{EnginePlugin, Screen, TICK_HZ};
use locus_protocol::{Command, CommandError, Entity, Id, Mode, Reply, Status};
use serde_json::{Value, json};

pub struct Engine(pub App);

/// A command as JSON, as clients send it.
pub fn command(json: Value) -> Command {
    serde_json::from_value(json.clone()).unwrap_or_else(|error| panic!("{json}: {error}"))
}

// Each test file uses its own part of it.
#[allow(dead_code)]
impl Engine {
    pub fn new() -> Self {
        Self::with(|_| {})
    }

    /// `game` adds the code of a game.
    pub fn with(game: impl FnOnce(&mut App)) -> Self {
        Self::over(App::new(), game)
    }

    /// In an app that has something already which has to be there before the engine.
    pub fn over(app: App, game: impl FnOnce(&mut App)) -> Self {
        Self::on(Screen::NoGpu, app, game)
    }

    /// With a GPU, or a Vulkan driver that stands in for one, such as lavapipe.
    pub fn with_gpu() -> Self {
        Self::on(Screen::Headless, App::new(), |_| {})
    }

    fn on(screen: Screen, mut app: App, game: impl FnOnce(&mut App)) -> Self {
        app.add_plugins(EnginePlugin { screen }).insert_resource(
            TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ)),
        );
        game(&mut app);
        locus_engine::finish(&mut app);
        app.update();
        Self(app)
    }

    /// With the view of the editor, without its frames.
    pub fn with_view() -> Self {
        let mut engine = Self::with(|app| {
            app.insert_resource(Screen::Editor);
        });
        engine.call(json!({"do": "new_scene"}));
        engine
    }
    pub fn point(&mut self, x: f32, y: f32) {
        let mut windows = self
            .0
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        let mut window = windows.single_mut(self.0.world_mut()).unwrap();
        window.set_cursor_position(Some(vec2(x, y)));
        self.0.update();
    }

    pub fn button(&mut self, state: ButtonState) {
        self.press(MouseButton::Left, state);
    }

    pub fn press(&mut self, button: MouseButton, state: ButtonState) {
        let mut windows = self
            .0
            .world_mut()
            .query_filtered::<bevy::prelude::Entity, With<PrimaryWindow>>();
        let window = windows.single(self.0.world()).unwrap();
        self.0.world_mut().write_message(MouseButtonInput {
            button,
            state,
            window,
        });
        self.0.update();
    }

    pub fn key(&mut self, key_code: KeyCode, state: ButtonState) {
        self.0.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window: bevy::prelude::Entity::PLACEHOLDER,
        });
    }

    /// The pointer moves by this much in the frame to come, wherever it is.
    pub fn motion(&mut self, x: f32, y: f32) {
        let delta = vec2(x, y);
        self.0.world_mut().write_message(MouseMotion { delta });
    }

    /// Where the person looks from.
    pub fn eye(&mut self) -> Transform {
        let world = self.0.world_mut();
        let mut eyes = world.query_filtered::<&Transform, With<TransformGizmoCamera>>();
        *eyes.single(world).unwrap()
    }

    /// Hands in several commands at once and runs frames until all are answered.
    pub fn ask_all(&mut self, commands: Vec<Command>) -> Vec<Answer> {
        self.ask_in(None, commands)
    }

    pub fn ask_in(&mut self, gesture: Option<Gesture>, commands: Vec<Command>) -> Vec<Answer> {
        let count = commands.len();
        let answers = Arc::new(Mutex::new(Vec::new()));
        for command in commands {
            let answers = answers.clone();
            let caller = Box::new(move |answer| answers.lock().unwrap().push(answer));
            self.0
                .world()
                .resource::<Inbox>()
                .push(0, command, gesture, caller);
        }
        while answers.lock().unwrap().len() < count {
            self.0.update();
        }
        std::mem::take(&mut *answers.lock().unwrap())
    }

    pub fn ask(&mut self, command: Command) -> Answer {
        self.ask_all(vec![command]).remove(0)
    }

    /// A command that must work.
    pub fn call(&mut self, json: Value) -> Reply {
        self.ask(command(json.clone()))
            .unwrap_or_else(|error| panic!("{json}: {error}"))
    }

    pub fn refused(&mut self, json: Value) -> CommandError {
        self.ask(command(json.clone()))
            .expect_err(&json.to_string())
    }

    pub fn spawn(&mut self, components: Value) -> Id {
        match self.call(json!({"do": "spawn", "components": components})) {
            Reply::Spawned(id) => id,
            other => panic!("{other:?}"),
        }
    }

    pub fn get(&mut self, id: Id) -> Entity {
        match self.call(json!({"do": "get", "id": id})) {
            Reply::Entity(entity) => entity,
            other => panic!("{other:?}"),
        }
    }

    pub fn status(&mut self) -> Status {
        match self.call(json!({"do": "status"})) {
            Reply::Status(status) => status,
            other => panic!("{other:?}"),
        }
    }

    /// The first entity of a name.
    pub fn named(&mut self, name: &str) -> Id {
        let Reply::Entities(all) = self.call(json!({"do": "query", "with": ["Name"]})) else {
            panic!("query answers with entities");
        };
        let found = all.iter().find(|one| one.name.as_deref() == Some(name));
        found
            .unwrap_or_else(|| panic!("nothing is called {name:?}"))
            .id
    }

    /// Everything there is to know about the scene.
    pub fn scene(&mut self) -> Vec<Entity> {
        let Reply::Entities(all) = self.call(json!({"do": "query"})) else {
            panic!("query answers with entities");
        };
        all.into_iter().map(|entity| self.get(entity.id)).collect()
    }

    /// Goes to a mode from Edit.
    pub fn enter(&mut self, mode: Mode) {
        match mode {
            Mode::Edit => {}
            Mode::Playing => drop(self.call(json!({"do": "play"}))),
            Mode::Paused => drop(self.call(json!({"do": "pause"}))),
        }
    }
}
