//! The one model behind the interface: the engine's life, and what it last said about the scene. Panels draw from it and
//! change the scene only through it.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use locus_protocol::{
    ClientError, Command, Components, Entity as Thing, Event, Id, Level, Log, Mode, Reply, Status,
};
use locus_view::Input;
use parallax::{gpui::LiveImage, prelude::*};
use serde_json::Value;

use crate::{
    engine::{Engine, News},
    files::Kind,
    known::{Branch, ICONS, Known},
    life::{Happening, Life},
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
const USES: [(Kind, &str, &str); 2] = [
    (Kind::Model, "Model", project::ASSETS),
    (Kind::Script, "Script", ""),
];
/// The console keeps this many lines, and drops the oldest `LOG_CUT` at once when it has more.
const LOG_MOST: usize = 10_000;
const LOG_CUT: usize = 1_000;

/// Whether the scene, or the list of scripts, is being read from the engine.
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
    reading: Reading,
    reading_scripts: Reading,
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
pub struct Refused(pub String);

impl EventEmitter<Refused> for Model {}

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
            reading: Reading::Idle,
            reading_scripts: Reading::Idle,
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
        self.reading_scripts = Reading::Idle;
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
        let broken = self
            .known
            .scripts
            .iter()
            .any(|script| script.error.is_some());
        if broken && self.reading_scripts == Reading::Idle {
            self.read_scripts(cx);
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
                    self.read_scripts(cx);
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
        self.read_scripts(cx);
        let run = self.run;
        let fetch = (ICONS.iter().map(|(name, _)| name.to_string()))
            .filter(|name| self.known.has_type(name))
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
            let shown = match shown {
                Some(get) => get.await,
                None => None,
            };
            model.update(cx, |model, cx| {
                if run != model.run {
                    return;
                }
                if let Some(Reply::Entities(entities)) = entities {
                    model.known.entities = entities;
                }
                // Deleted meanwhile, or nothing selected: nothing to show.
                model.known.shown = match shown {
                    Some(Ok(Reply::Entity(entity))) => Some(entity),
                    _ => None,
                };
                if std::mem::replace(&mut model.reading, Reading::Idle) == Reading::Outdated {
                    model.read(cx);
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Reads the scripts' states. Apart from the scene, as the answer waits until they are built.
    fn read_scripts(&mut self, cx: &mut Context<Self>) {
        if !self.known.has_type("Script") {
            return;
        }
        if self.reading_scripts != Reading::Idle {
            self.reading_scripts = Reading::Outdated;
            return;
        }
        self.reading_scripts = Reading::Busy;
        let (run, scripts) = (self.run, self.quietly(Command::Scripts {}, None));
        cx.spawn(async move |model, cx| {
            let scripts = scripts.await;
            model.update(cx, |model, cx| {
                if run != model.run {
                    return;
                }
                if let Some(Ok(Reply::Scripts(scripts))) = scripts
                    && model.known.scripts != scripts
                {
                    model.known.scripts = scripts;
                    cx.notify();
                }
                let reading = std::mem::replace(&mut model.reading_scripts, Reading::Idle);
                if reading == Reading::Outdated {
                    model.read_scripts(cx);
                }
            })
        })
        .detach();
    }

    /// Shows a text of the project in the person's own editor.
    pub fn open_text(&self, place: &Spot, cx: &mut Context<Self>) {
        if let Err(error) = source::open(&self.project, place) {
            cx.emit(Refused(format!("No editor opened: {error}")));
        }
    }

    /// The bare answer; `None` when the engine is gone.
    fn quietly(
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
                    cx.emit(Refused(error.to_string()));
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

    /// Puts a value in the shown entity, here at once and in the engine as soon as it keeps up.
    pub fn edit(&mut self, place: &Place, new: Value, gesture: u64, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.known.shown else {
            return;
        };
        let id = shown.id;
        let Some(component) = shown.components.get_mut(&place.component) else {
            return;
        };
        let Some(edit) = place.edit(component, new) else {
            return;
        };
        schema::apply(component, &edit);
        let command = match edit.path.is_empty() {
            true => Command::Insert {
                id,
                components: Components::from([(place.component.clone(), edit.value)]),
            },
            false => Command::Set {
                id,
                component: place.component.clone(),
                path: edit.path,
                value: edit.value,
            },
        };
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
        cx.notify();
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
                        cx.emit(Refused(error.to_string()));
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

    /// Puts a file of the project into the scene: a model as an entity of its own, under `target` if there is one, a script
    /// onto `target`.
    pub fn put(&self, path: &Path, kind: Kind, target: Option<Id>, cx: &mut Context<Self>) {
        let refuse = |why: String, cx: &mut Context<Self>| cx.emit(Refused(why));
        let Some((_, component, from)) = USES.iter().find(|(used, ..)| *used == kind) else {
            return refuse(
                "Only models and scripts can be put into a scene.".into(),
                cx,
            );
        };
        let Ok(file) = path.strip_prefix(from) else {
            return refuse(
                format!("The engine only finds it in the {from} folder."),
                cx,
            );
        };
        let file: Vec<_> = (file.components().map(Component::as_os_str))
            .map(|part| part.to_string_lossy())
            .collect();
        let known = self
            .known
            .types
            .iter()
            .find(|known| known.name == *component);
        let value = known.and_then(|known| schema::naming(&known.default, &file.join("/")));
        let Some(value) = value else {
            return refuse(format!("This engine has no {component} component."), cx);
        };
        let mut components = Components::from([(component.to_string(), value)]);
        match (kind, target) {
            (Kind::Script, None) => refuse("Drop a script on an entity.".into(), cx),
            (Kind::Script, Some(id)) => {
                self.tell(Command::Insert { id, components }, cx);
                // So that it is seen which one got it.
                self.tell(Command::Select { ids: vec![id] }, cx);
            }
            _ => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                components.insert("Name".into(), Value::String(name.into()));
                self.add(components, target, cx);
            }
        }
    }

    /// Like `put`, onto what is seen at a point of the view, in its pixels.
    pub fn put_at(&self, path: PathBuf, kind: Kind, (x, y): (f32, f32), cx: &mut Context<Self>) {
        if kind != Kind::Script {
            return self.put(&path, kind, None, cx);
        }
        let picked = self.ask(Command::Pick { x, y }, cx);
        cx.spawn(async move |model, cx| {
            if let Some(Reply::Picked(target)) = picked.await {
                let put = |model: &mut Self, cx: &mut Context<Self>| {
                    model.put(&path, kind, target, cx);
                };
                model.update(cx, put).ok();
            }
        })
        .detach();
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
