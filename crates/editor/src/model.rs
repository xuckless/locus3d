//! The one model behind the interface: the engine's life, and what it last said about the scene. Panels draw from it and
//! change the scene only through it.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use locus_project::trust::Trusted;
use locus_protocol::{
    ClientError, Command, CommandError, Components, Entity as Thing, Event, Id, Level, Log, Mode,
    PoseFrom, Reply, Status,
};
use locus_view::Input;
use parallax::{gpui::LiveImage, prelude::*};
use serde_json::{Value, json};

use crate::{
    engine::{Engine, News},
    files::{Kind, Listing, write_whole},
    known::{Branch, ICONS, JIGGLE, Known, MATERIAL, Material, label},
    life::{Happening, Life},
    presets::{Preset, SCATTER},
    project,
    schema::{self, Place},
    source::{self, Spot},
};

/// How often the engine's silence is looked at.
const WATCH: Duration = Duration::from_millis(500);
/// Without a new picture for longer, the engine is said to be at work.
const HITCH: Duration = Duration::from_secs(1);
/// What a file becomes when it is put into the scene: its kind, the component that names it, and the directory of the
/// project that the name starts from. An engine without the component can't use the file.
const USES: [(Kind, &str, &str); 4] = [
    (Kind::Model, "Model", project::ASSETS),
    (Kind::Scene, "Instance", ""),
    (Kind::Script, "Script", ""),
    (Kind::Material, "Material", project::ASSETS),
];
/// Those that go onto an entity and don't become one.
const WORN: [Kind; 3] = [Kind::Script, Kind::Material, Kind::Pose];
/// The console keeps this many lines, and drops the oldest `LOG_CUT` at once when it has more.
const LOG_MOST: usize = 10_000;
const LOG_CUT: usize = 1_000;

/// Whether the scene, or what its files are like, is being read from the engine.
#[derive(Clone, Copy, PartialEq)]
enum Reading {
    Idle,
    Busy,
    /// It changed while being read: read it again.
    Outdated,
}

/// The edits of a gesture on their way: one asked at a time, and of those that came meanwhile only the last counts.
enum Stream {
    Idle,
    Waiting(u64),
    Behind(u64, Command),
}

pub struct Model {
    binary: PathBuf,
    /// The directory the engine runs in.
    pub project: PathBuf,
    /// Its files, as the asset browser last saw them.
    pub files: Listing,
    /// The name of the GPU that draws the editor.
    gpu: Option<String>,
    /// What a restart opens.
    scene: Option<PathBuf>,
    pub life: Life,
    /// The process behind `life`; none once it has ended.
    engine: Option<Engine>,
    /// Counts the processes, so news of an earlier one can be told apart.
    pub run: u32,
    news: UnboundedSender<(u32, News)>,
    pub picture: LiveImage,
    pub frames_per_second: Option<f32>,
    /// It runs, and shows nothing new: a long step, or a scene being loaded.
    pub working: bool,
    pub known: Known,
    /// The material file that was opened from the assets, by its path in there. Else the shown entity's is shown.
    pub opened: Option<String>,
    reading: Reading,
    reading_files: Reading,
    stream: Stream,
    /// Counts the gestures (`Request::gesture`).
    gestures: u64,
    /// The last gesture whose refusal was told: one message is enough for a whole drag.
    complained: u64,
    pub log: Vec<Log>,
    /// Lines cut from the front of `log` so far.
    pub log_cut: usize,
}

/// The engine would not do something. Why, for a person.
pub enum Refused {
    Because(String),
    /// The entity comes from this scene file of the project, and can only be moved or deleted there.
    PartOfScene(String),
}

impl From<CommandError> for Refused {
    fn from(error: CommandError) -> Self {
        match error {
            CommandError::InBatch { error, .. } => (*error).into(),
            CommandError::PartOfScene { scene, .. } => Self::PartOfScene(scene),
            _ => Self::Because(error.to_string()),
        }
    }
}

impl EventEmitter<Refused> for Model {}

/// The person wants this scene opened. The editor asks about unsaved changes first.
pub struct OpenScene(pub PathBuf);

impl EventEmitter<OpenScene> for Model {}

/// A panel names a place in a text that the person wants to see. The editor has the texts.
pub struct ShowText(pub Spot);

impl EventEmitter<ShowText> for Model {}

impl Model {
    pub fn new(
        binary: PathBuf,
        project: PathBuf,
        scene: Option<PathBuf>,
        gpu: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (news, mut heard) = unbounded();
        cx.spawn(async move |model, cx| {
            while let Some((run, news)) = heard.next().await {
                if (model.update(cx, |model, cx| model.hear(run, news, cx))).is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |model, cx| {
            loop {
                cx.background_executor().timer(WATCH).await;
                if model.update(cx, |model, cx| model.watch(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        let mut model = Self {
            binary,
            project,
            files: Listing::default(),
            gpu,
            scene,
            life: Life::Starting,
            engine: None,
            run: 0,
            news,
            picture: LiveImage::new(),
            frames_per_second: None,
            working: false,
            known: Known::default(),
            opened: None,
            reading: Reading::Idle,
            reading_files: Reading::Idle,
            stream: Stream::Idle,
            gestures: 0,
            complained: 0,
            log: Vec::new(),
            log_cut: 0,
        };
        model.launch(cx);
        model
    }

    fn launch(&mut self, cx: &mut Context<Self>) {
        self.run += 1;
        self.forget();
        let started = Engine::start(
            &self.binary,
            &self.project,
            self.scene.as_deref(),
            self.gpu.as_deref(),
            self.picture.clone(),
            self.run,
            self.news.clone(),
        );
        match started {
            Ok(engine) => self.engine = Some(engine),
            Err(error) => {
                let why = format!("{} did not start: {error}.", self.binary.display());
                self.happen(Happening::Gone(why), cx);
            }
        }
    }

    /// What was known of a process that is no longer ours.
    fn forget(&mut self) {
        self.known = Known::default();
        self.frames_per_second = None;
        self.working = false;
        self.reading = Reading::Idle;
        self.reading_files = Reading::Idle;
        self.stream = Stream::Idle;
    }

    /// The one place where `life` changes, and what each new state brings with it.
    pub fn happen(&mut self, happening: Happening, cx: &mut Context<Self>) {
        let Some(next) = self.life.next(happening) else {
            return;
        };
        self.life = next;
        match &self.life {
            Life::Starting => {
                if let Some(old) = self.engine.take() {
                    old.kill();
                }
                self.launch(cx);
            }
            Life::Running => self.meet(cx),
            Life::NotResponding(_) | Life::WaitedFor => {}
            Life::Ended(why) => {
                let text = format!("The engine is gone. {why}");
                self.engine = None;
                self.forget();
                self.write(Log {
                    level: Level::Error,
                    from: "editor".into(),
                    text,
                });
            }
        }
        cx.notify();
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &self.engine else {
            return;
        };
        let pulse = engine.pulse();
        let working = self.life == Life::Running && pulse.drew.elapsed() > HITCH;
        if std::mem::replace(&mut self.working, working) != working {
            self.frames_per_second = None;
            cx.notify();
        }
        let stuck = self
            .life
            .stuck(pulse.heard.elapsed(), pulse.moved.elapsed());
        self.happen(stuck.map_or(Happening::Heard, Happening::Silence), cx);
        // An error that is mended is no news from the engine.
        let broken = self.known.wrong().next().is_some();
        if broken && self.reading_files == Reading::Idle {
            self.read_files(cx);
        }
    }

    fn hear(&mut self, run: u32, news: News, cx: &mut Context<Self>) {
        if run != self.run {
            return;
        }
        match news {
            News::Ready => self.happen(Happening::Ready, cx),
            News::Gone(why) => self.happen(Happening::Gone(why), cx),
            News::Rate(rate) => self.frames_per_second = Some(rate),
            News::Event(Event::Changed(status)) => self.changed(status, cx),
            News::Event(Event::Log(log)) => {
                let broken = log.level == Level::Error && Spot::of_log(&log).is_some();
                self.write(log);
                if broken {
                    self.read_files(cx);
                }
            }
        }
        cx.notify();
    }

    fn write(&mut self, log: Log) {
        self.log.push(log);
        if self.log.len() > LOG_MOST {
            self.log.drain(..LOG_CUT);
            self.log_cut += LOG_CUT;
        }
    }

    pub fn clear_log(&mut self, cx: &mut Context<Self>) {
        self.log_cut += self.log.len();
        self.log.clear();
        cx.notify();
    }

    /// Learns the types and the state of an engine that has just begun to listen.
    fn meet(&mut self, cx: &mut Context<Self>) {
        let types = self.ask(Command::Types {}, cx);
        let status = self.ask(Command::Status {}, cx);
        let run = self.run;
        cx.spawn(async move |model, cx| {
            let (types, status) = (types.await, status.await);
            model.update(cx, |model, cx| {
                if run != model.run {
                    return;
                }
                if let Some(Reply::Types(types)) = types {
                    model.known.types = types;
                }
                if let Some(Reply::Status(status)) = status {
                    // The types decide what is read, so what was read without them does not count.
                    model.known.status = None;
                    model.changed(status, cx);
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn changed(&mut self, status: Status, cx: &mut Context<Self>) {
        // A pause or a step leaves the entities elsewhere than last seen, without a new revision.
        let seen = |status: &Status| {
            let Status {
                revision,
                mode,
                tick,
                ..
            } = *status;
            (revision, mode, tick, status.selected.clone())
        };
        let same = self.known.status.as_ref().map(seen) == Some(seen(&status));
        self.scene.clone_from(&status.scene);
        if self.known.selected() != status.selected {
            self.opened = None;
        }
        self.known.status = Some(status);
        if !same {
            self.read(cx);
        }
    }

    /// Reads the scene again, once however often this is called while it is being read.
    fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading != Reading::Idle {
            self.reading = Reading::Outdated;
            return;
        }
        self.reading = Reading::Busy;
        self.read_files(cx);
        let run = self.run;
        let fetch = (ICONS.iter().map(|(name, ..)| *name).chain([JIGGLE]))
            .filter(|name| self.known.has_type(name))
            .map(Into::into)
            .collect();
        let entities = self.ask(
            Command::Query {
                with: Vec::new(),
                without: Vec::new(),
                fetch,
            },
            cx,
        );
        let shown = (self.known.selected().first().copied())
            .map(|id| self.quietly(Command::Get { id }, None));
        cx.spawn(async move |model, cx| {
            let entities = entities.await;
            // Deleted meanwhile, or nothing selected: nothing to show.
            let shown = match shown {
                Some(get) => match get.await {
                    Some(Ok(Reply::Entity(entity))) => Some(entity),
                    _ => None,
                },
                None => None,
            };
            let plays = (shown.as_ref()).filter(|shown| shown.components.contains_key("Model"));
            let animations = match plays.map(|shown| Command::Animations { id: shown.id }) {
                Some(ask) => (model.read_with(cx, |model, _| model.quietly(ask, None))?).await,
                None => None,
            };
            model.update(cx, |model, cx| {
                if run != model.run {
                    return;
                }
                if let Some(Reply::Entities(entities)) = entities {
                    model.known.entities = entities;
                }
                model.known.shown = shown;
                model.known.animations = match animations {
                    Some(Ok(Reply::Animations(animations))) => animations,
                    _ => Vec::new(),
                };
                if std::mem::replace(&mut model.reading, Reading::Idle) == Reading::Outdated {
                    model.read(cx);
                }
                model.read_materials(cx);
                cx.notify();
            })
        })
        .detach();
    }

    /// Reads what the scripts, graphs and behaviours are like. Apart from the scene, as one answer waits until the scripts are built.
    fn read_files(&mut self, cx: &mut Context<Self>) {
        if self.known.types.is_empty() {
            return;
        }
        if self.reading_files != Reading::Idle {
            self.reading_files = Reading::Outdated;
            return;
        }
        self.reading_files = Reading::Busy;
        // Each only where there are such files: else the engine refuses.
        let read = |command, component| {
            let command = self.known.has_type(component).then_some(command);
            let answer = command.map(|command| self.quietly(command, None));
            async move { answer?.await?.ok() }
        };
        let graphs = read(Command::Graphs {}, "AnimationGraph");
        let behaviours = read(Command::Behaviours {}, "Behaviour");
        let scripts = read(Command::Scripts {}, "Script");
        let run = self.run;
        cx.spawn(async move |model, cx| {
            let graphs = graphs.await;
            model.update(cx, |model, cx| {
                if let Some(Reply::Graphs(graphs)) = graphs
                    && run == model.run
                    && model.known.graphs != graphs
                {
                    model.known.graphs = graphs;
                    cx.notify();
                }
            })?;
            let (scripts, behaviours) = (scripts.await, behaviours.await);
            model.update(cx, |model, cx| {
                if run != model.run {
                    return;
                }
                if let Some(Reply::Scripts(scripts)) = scripts
                    && model.known.scripts != scripts
                {
                    model.known.scripts = scripts;
                    cx.notify();
                }
                if let Some(Reply::Behaviours(behaviours)) = behaviours
                    && model.known.behaviours != behaviours
                {
                    model.known.behaviours = behaviours;
                    cx.notify();
                }
                let reading = std::mem::replace(&mut model.reading_files, Reading::Idle);
                if reading == Reading::Outdated {
                    model.read_files(cx);
                }
            })
        })
        .detach();
    }

    /// Reads the materials, and all of the one that is shown.
    pub fn read_materials(&mut self, cx: &mut Context<Self>) {
        // In a component a name that is empty is none.
        let named = |component: &str, field: &str| {
            let name = self.known.value(component)?.pointer(field)?.as_str()?;
            Some(name.to_string()).filter(|name| !name.is_empty())
        };
        if !self.known.has_type("Material") {
            return;
        }
        let shown = self.known.shown.as_ref().map(|shown| shown.id);
        let id = shown.filter(|_| named("Model", "").is_some());
        let (opened, file) = (self.opened.clone(), named("Material", "/file"));
        let file = opened.clone().or(file);
        let ask = Command::Materials {
            id,
            file: file.clone(),
        };
        let (run, answer) = (self.run, self.quietly(ask, None));
        cx.spawn(async move |model, cx| {
            let answer = answer.await;
            model.update(cx, |model, cx| {
                // What was opened or selected meanwhile is asked for by itself.
                let now = model.known.shown.as_ref().map(|shown| shown.id);
                if run != model.run || model.opened != opened || now != shown {
                    return;
                }
                let materials = match answer {
                    Some(Ok(Reply::Materials(materials))) => Some(materials),
                    _ => None,
                };
                model.known.material = file.zip(materials.as_ref()).map(|(file, materials)| {
                    let value = materials.value.clone();
                    Material { file, value }
                });
                model.known.materials = materials;
                cx.notify();
            })
        })
        .detach();
    }

    /// Shows a material file in the inspector, or what the scene has selected.
    pub fn open_material(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        self.opened = file;
        self.read_materials(cx);
        cx.notify();
    }

    /// Opens a file of the project where files of its kind are changed.
    pub fn open(&mut self, file: &Path, cx: &mut Context<Self>) {
        let path = self.project.join(file);
        match Kind::of(file) {
            Kind::Scene => cx.emit(OpenScene(path)),
            Kind::Script | Kind::Text => cx.emit(ShowText(Spot::of_file(file))),
            Kind::Material => match within(file, project::ASSETS) {
                Ok(file) => self.open_material(Some(file), cx),
                Err(why) => cx.emit(Refused::Because(why)),
            },
            Kind::Pose => match self.known.posed() {
                Some(id) => self.take_pose(file, id, cx),
                None => cx.emit(Refused::Because(
                    "Choose a model that takes the pose.".into(),
                )),
            },
            _ => cx.open_with_system(&path),
        }
    }

    /// Shows a text of the project in the person's own editor.
    pub fn open_external(&self, place: &Spot, cx: &mut Context<Self>) {
        if let Err(error) = source::open(&self.project, place) {
            cx.emit(Refused::Because(format!("No editor opened: {error}")));
        }
    }

    /// The bare answer; `None` when the engine is gone.
    pub fn quietly(
        &self,
        command: Command,
        gesture: Option<u64>,
    ) -> impl Future<Output = Option<Result<Reply, ClientError>>> + use<> {
        let answer = self
            .engine
            .as_ref()
            .map(|engine| engine.ask(command, gesture));
        async move { answer?.await.ok() }
    }

    /// Asks the engine, and tells the person if it refuses. `None` then, or when the engine is gone, which shows by itself.
    pub fn ask(&self, command: Command, cx: &mut Context<Self>) -> Task<Option<Reply>> {
        self.ask_in_gesture(command, None, cx)
    }

    fn ask_in_gesture(
        &self,
        command: Command,
        gesture: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Task<Option<Reply>> {
        let answer = self.quietly(command, gesture);
        cx.spawn(async move |model, cx| match answer.await? {
            Ok(reply) => Some(reply),
            // Only a call with a time limit is slow.
            Err(ClientError::Gone | ClientError::Slow(_)) => None,
            Err(ClientError::Refused(error)) => {
                let tell = |model: &mut Self, cx: &mut Context<Self>| {
                    cx.emit(Refused::from(error));
                    // The panels may already show what was asked for.
                    model.read(cx);
                };
                model.update(cx, tell).ok();
                None
            }
        })
    }

    pub fn tell(&self, command: Command, cx: &mut Context<Self>) {
        self.ask(command, cx).detach();
    }

    pub fn input(&mut self, input: Input) {
        if let Some(engine) = &mut self.engine {
            engine.input(input);
        }
    }

    /// A number for edits that one undo takes back together.
    pub fn new_gesture(&mut self) -> u64 {
        self.gestures += 1;
        self.gestures
    }

    /// Puts a value in the shown entity or material, here at once and in the engine as soon as it keeps up.
    pub fn edit(&mut self, place: &Place, new: Value, gesture: u64, cx: &mut Context<Self>) {
        let Some(component) = self.known.value_mut(&place.component) else {
            return;
        };
        let Some(edit) = place.edit(component, new) else {
            return;
        };
        schema::apply(component, &edit);
        let schema::Edit { path, value } = edit;
        let command = match (&self.known.material, &self.known.shown) {
            (Some(material), _) if place.component == MATERIAL => Command::SetMaterial {
                file: material.file.clone(),
                path,
                // A file need not say that there is no picture.
                value: Some(value).filter(|value| value != "").unwrap_or_default(),
            },
            (_, Some(Thing { id, .. })) if path.is_empty() => Command::Insert {
                id: *id,
                components: Components::from([(place.component.clone(), value)]),
            },
            (_, Some(Thing { id, .. })) => Command::Set {
                id: *id,
                component: place.component.clone(),
                path,
                value,
            },
            _ => return,
        };
        self.stream(gesture, command, cx);
        cx.notify();
    }

    /// Asks for the next edit of a gesture, as soon as the engine keeps up.
    pub fn stream(&mut self, gesture: u64, command: Command, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.stream, Stream::Idle) {
            Stream::Waiting(asked) | Stream::Behind(asked, _) if asked == gesture => {
                self.stream = Stream::Behind(gesture, command);
            }
            Stream::Behind(earlier, last) => {
                self.ask_in_gesture(last, Some(earlier), cx).detach();
                self.send(gesture, command, cx);
            }
            Stream::Waiting(_) | Stream::Idle => self.send(gesture, command, cx),
        }
    }

    fn send(&mut self, gesture: u64, command: Command, cx: &mut Context<Self>) {
        self.stream = Stream::Waiting(gesture);
        let (run, answer) = (self.run, self.quietly(command, Some(gesture)));
        cx.spawn(async move |model, cx| {
            let answer = answer.await;
            model.update(cx, |model, cx| {
                if run != model.run {
                    return;
                }
                match std::mem::replace(&mut model.stream, Stream::Idle) {
                    Stream::Behind(asked, last) if asked == gesture => {
                        model.send(gesture, last, cx);
                    }
                    Stream::Waiting(asked) if asked == gesture => {}
                    // A later gesture's.
                    other => model.stream = other,
                }
                if let Some(Err(ClientError::Refused(error))) = answer {
                    if model.complained != gesture {
                        model.complained = gesture;
                        cx.emit(Refused::from(error));
                    }
                    // The panels already show what was asked for.
                    model.read(cx);
                }
            })
        })
        .detach();
    }

    /// Reads the shown entity again, for a running game that moves it: that is no news from the engine.
    pub fn follow(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let settled = self.reading == Reading::Idle && matches!(self.stream, Stream::Idle);
        let id = match &self.known.shown {
            Some(shown) if settled && self.known.mode() == Some(Mode::Playing) => shown.id,
            _ => return Task::ready(()),
        };
        let (run, get) = (self.run, self.quietly(Command::Get { id }, None));
        cx.spawn(async move |model, cx| {
            let got = get.await;
            let update = |model: &mut Self, cx: &mut Context<Self>| {
                let same = model
                    .known
                    .shown
                    .as_ref()
                    .is_some_and(|shown| shown.id == id);
                let playing = model.known.mode() == Some(Mode::Playing);
                // What was edited or stopped meanwhile is newer.
                if run != model.run || !same || !playing || !matches!(model.stream, Stream::Idle) {
                    return;
                }
                match got {
                    Some(Ok(Reply::Entity(entity))) => model.known.shown = Some(entity),
                    // The game took it away, and maybe more.
                    Some(Err(ClientError::Refused(_))) => model.read(cx),
                    _ => {}
                }
                cx.notify();
            };
            model.update(cx, update).ok();
        })
    }

    /// Makes an entity and selects it.
    pub fn add(&self, components: Components, parent: Option<Id>, cx: &mut Context<Self>) {
        let made = self.ask(Command::Spawn { components, parent }, cx);
        cx.spawn(async move |model, cx| {
            if let Some(Reply::Spawned(id)) = made.await {
                let select = Command::Select { ids: vec![id] };
                model.update(cx, |model, cx| model.tell(select, cx)).ok();
            }
        })
        .detach();
    }

    /// Makes a preset's entities, the first under `parent`, or the terrain it needs, and the others at the top, and selects
    /// the first. One gesture, so one undo step.
    pub fn add_preset(
        &mut self,
        preset: &'static Preset,
        parent: Option<Id>,
        cx: &mut Context<Self>,
    ) {
        if let Some(script) = preset.script
            && let Err(error) = self.write_script(script)
        {
            return cx.emit(Refused::Because(format!("{}: {error}", script.0)));
        }
        let is_camera = |entity: &&Thing| entity.components.contains_key("Camera3d");
        let first = self.known.entities.iter().find(is_camera);
        if let Some(first) = first.filter(|_| preset.has("Camera3d")) {
            cx.emit(Refused::Because(format!(
                "The game is seen through the scene's first camera, {}. Delete it to look through the new one.",
                label(first)
            )));
        }
        let parent = match preset.has(SCATTER) {
            true => self.known.terrain().map(|terrain| terrain.id),
            false => parent,
        };
        let gesture = self.new_gesture();
        let pieces = preset.pieces;
        cx.spawn(async move |model, cx| {
            let mut made = None;
            for piece in pieces {
                let components = piece.components(made);
                let parent = parent.filter(|_| made.is_none());
                let spawn = Command::Spawn { components, parent };
                let spawned = model.update(cx, |model, cx| {
                    model.ask_in_gesture(spawn, Some(gesture), cx)
                })?;
                let Some(Reply::Spawned(id)) = spawned.await else {
                    return Ok(());
                };
                made.get_or_insert(id);
            }
            let ids = made.into_iter().collect();
            model.update(cx, |model, cx| model.tell(Command::Select { ids }, cx))
        })
        .detach();
    }

    /// Writes the script of a preset, unless the project has it already.
    fn write_script(&self, (file, text): (&str, &str)) -> io::Result<()> {
        let path = self.project.join(file);
        if path.exists() {
            return Ok(());
        }
        fs::create_dir_all(path.parent().expect("it is in the project"))?;
        write_whole(&path, text)
    }

    /// Puts a file of the project into the scene: a script or a material onto `target`, anything else as an entity of its
    /// own, under `target` if there is one.
    pub fn put(&self, path: &Path, kind: Kind, target: Option<Id>, cx: &mut Context<Self>) {
        let bare = |id: &Id| {
            let entity = self.known.entities.iter().find(|entity| entity.id == *id);
            let has = |entity: &Thing, name| entity.components.contains_key(name);
            !id.is_inner() && !entity.is_some_and(|it| has(it, "Shape") || has(it, "Model"))
        };
        if let (Kind::Pose, Some(id)) = (kind, target) {
            // Of all of the model, whichever of its parts it fell on.
            let mut line = self.known.line(id);
            let model = line.find(|entity| entity.components.contains_key("Model"));
            return match model {
                Some(model) => self.take_pose(path, model.id, cx),
                None => cx.emit(Refused::Because("Only a model takes a pose.".into())),
            };
        }
        match (WORN.contains(&kind), target, self.component_of(path, kind)) {
            (_, _, Err(why)) => cx.emit(Refused::Because(why)),
            (true, None, _) => {
                cx.emit(Refused::Because(
                    "Drop it on something in the scene.".into(),
                ));
            }
            (true, Some(id), _) if kind == Kind::Material && bare(&id) => {
                let why = "Only shapes, models and their parts are made of a material.";
                cx.emit(Refused::Because(why.into()));
            }
            (true, Some(id), Ok(components)) => {
                self.tell(Command::Insert { id, components }, cx);
                // So that it is seen which one got it.
                self.tell(Command::Select { ids: vec![id] }, cx);
            }
            (_, _, Ok(components)) => self.add(components, target, cx),
        }
    }

    fn take_pose(&self, path: &Path, id: Id, cx: &mut Context<Self>) {
        let command = Command::UsePose {
            id,
            from: PoseFrom::File(path.to_string_lossy().into_owned()),
            mirrored: false,
            amount: 1.,
        };
        self.tell(command, cx);
    }

    /// What names a file in the scene, and the entity after it if it gets one of its own. Or why it can't be there.
    fn component_of(&self, path: &Path, kind: Kind) -> Result<Components, String> {
        let (_, component, from) = (USES.iter().find(|(used, ..)| *used == kind))
            .ok_or("Only models, scenes, scripts and materials can be put into a scene.")?;
        let file = within(path, from)?;
        let known = (self.known.types.iter()).find(|known| known.name == *component);
        let value = known
            .and_then(|known| schema::naming(&known.default, &file))
            .ok_or_else(|| format!("This engine has no {component} component."))?;
        let mut components = Components::from([(component.to_string(), value)]);
        if !WORN.contains(&kind) {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            components.insert("Name".into(), Value::String(name.into()));
        }
        Ok(components)
    }

    /// Like `put`, at a point of the view, in its pixels: a script or a material onto what is seen there, anything else
    /// where the sight ends, at the top of the scene.
    pub fn put_at(&self, path: PathBuf, kind: Kind, (x, y): (f32, f32), cx: &mut Context<Self>) {
        let picked = self.ask(Command::Pick { x, y }, cx);
        cx.spawn(async move |model, cx| {
            let Some(Reply::Picked(picked)) = picked.await else {
                return;
            };
            let put = |model: &mut Self, cx: &mut Context<Self>| match WORN.contains(&kind) {
                true => model.put(&path, kind, picked.and_then(|picked| picked.id), cx),
                false => match model.component_of(&path, kind) {
                    Err(why) => cx.emit(Refused::Because(why)),
                    Ok(mut components) => {
                        // In the sky there is no place: the engine's own.
                        components.extend(picked.map(|picked| {
                            let place = json!({"translation": picked.point});
                            ("Transform".into(), place)
                        }));
                        model.add(components, None, cx);
                    }
                },
            };
            model.update(cx, put).ok();
        })
        .detach();
    }

    /// Has an entity and all in it as their own files say again: what this scene changed there is taken back.
    pub fn revert_in(&self, id: Id, cx: &mut Context<Self>) {
        let is_in = |entity: &&Thing| self.known.line(entity.id).any(|above| above.id == id);
        let changed = (self.known.entities.iter()).filter(|entity| !entity.changed.is_empty());
        let edits = (changed.filter(is_in))
            .map(|entity| Command::Revert {
                id: entity.id,
                components: Vec::new(),
            })
            .collect();
        self.tell(Command::Batch { edits }, cx);
    }

    /// Copies the selected entities with all under them, beside the originals, and selects the copies. A batch for each
    /// level of the tree, as a spawn can't name a parent made in the same batch; one gesture, so one undo step.
    pub fn duplicate(&mut self, cx: &mut Context<Self>) {
        fn below(branches: &[Branch], id: Id) -> Option<&Branch> {
            (branches.iter()).find_map(|b| {
                if b.id == id {
                    Some(b)
                } else {
                    below(&b.children, id)
                }
            })
        }
        let gesture = self.new_gesture();
        let tree = self.known.tree();
        let parent = |id| self.known.entities.iter().find(|e| e.id == id)?.parent;
        let mut level: Vec<(Branch, Option<Id>)> = (self.known.selected_roots().into_iter())
            .filter_map(|id| Some((below(&tree, id)?.clone(), parent(id))))
            .collect();
        cx.spawn(async move |model, cx| {
            let mut copies = None;
            while !level.is_empty() {
                let gets = model.update(cx, |model, cx| {
                    let get =
                        |(branch, _): &(Branch, _)| model.ask(Command::Get { id: branch.id }, cx);
                    level.iter().map(get).collect::<Vec<_>>()
                })?;
                let mut edits = Vec::new();
                for (get, (_, parent)) in gets.into_iter().zip(&level) {
                    let Some(Reply::Entity(Thing { components, .. })) = get.await else {
                        return Ok(());
                    };
                    edits.push(Command::Spawn {
                        components,
                        parent: *parent,
                    });
                }
                let made = model.update(cx, |model, cx| {
                    model.ask_in_gesture(Command::Batch { edits }, Some(gesture), cx)
                })?;
                let Some(Reply::Batch(replies)) = made.await else {
                    return Ok(());
                };
                let ids: Vec<Id> = (replies.iter())
                    .filter_map(|reply| match reply {
                        Reply::Spawned(id) => Some(*id),
                        _ => None,
                    })
                    .collect();
                level = (level.into_iter().zip(&ids))
                    .flat_map(|((branch, _), id)| {
                        branch.children.into_iter().map(|child| (child, Some(*id)))
                    })
                    .collect();
                copies.get_or_insert(ids);
            }
            let ids = copies.unwrap_or_default();
            model.update(cx, |model, cx| model.tell(Command::Select { ids }, cx))
        })
        .detach();
    }

    /// The project's real place, if it came from elsewhere and nobody has allowed it to run its code.
    pub fn foreign(&self) -> Option<PathBuf> {
        let status = self.known.status.as_ref()?;
        (!status.trusted).then_some(())?;
        self.project.canonicalize().ok()
    }

    /// Lets it, from now on. The engine sees that by itself.
    pub fn allow(&self) -> io::Result<PathBuf> {
        Trusted::own().allow(&self.project)
    }

    /// The open scene's file.
    pub fn scene(&self) -> Option<&Path> {
        self.scene.as_deref()
    }

    /// This project is done with. An engine that listens ends by itself when its view closes.
    pub fn leave(&mut self) {
        if let Some(engine) = self.engine.take()
            && matches!(self.life, Life::NotResponding(_) | Life::WaitedFor)
        {
            engine.kill();
        }
    }
}

/// What the engine calls a file that it looks for in a folder of the project.
fn within(path: &Path, from: &str) -> Result<String, String> {
    let file = (path.strip_prefix(from))
        .map_err(|_| format!("The engine only finds it in the {from} folder."))?;
    let parts = file.components().map(Component::as_os_str);
    let parts: Vec<_> = parts.map(|part| part.to_string_lossy()).collect();
    Ok(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_names_the_scene_an_entity_comes_from() {
        let inner = || CommandError::PartOfScene {
            instance: Id(1),
            scene: "tree.bsn".into(),
        };
        let batch = |error| CommandError::InBatch {
            index: 0,
            error: Box::new(error),
        };
        let rows = [
            (inner(), Some("tree.bsn")),
            (batch(inner()), Some("tree.bsn")),
            (batch(CommandError::NoHistory), None),
        ];
        for (error, expected) in rows {
            let words = error.to_string();
            let scene = match Refused::from(error) {
                Refused::PartOfScene(scene) => Some(scene),
                Refused::Because(_) => None,
            };
            assert_eq!(scene.as_deref(), expected, "{words}");
        }
    }
}
