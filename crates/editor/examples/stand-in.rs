//! A stand-in for the engine: speaks the view and the command socket over a small made-up scene, and draws it as flat
//! squares seen from above, without a GPU. For working on the editor alone: `locus-editor --engine .../examples/stand-in`.

use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{self, BufReader},
    os::{fd::AsFd, unix::fs::FileExt, unix::net::UnixListener},
    path::PathBuf,
    process,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use locus_protocol::{
    Command, CommandError, Components, Entity, Event, FromEngine, Id, Level, Log, Mode, Reply,
    Request, Status, Stroke, Tool, Type, engine_socket, read_message, write_message,
};
use locus_view::{Button, Input, Layout, RING, Socket, ToEditor, ToEngine};
use serde_json::{Value, json};

/// "No modifier known": the ring is plain memory (src/engine.rs).
const PLAIN_MEMORY: u64 = 0x00ff_ffff_ffff_ffff;
/// Pixels to a metre.
const ZOOM: f32 = 60.;

type Answer = Result<Reply, CommandError>;
type Scene = BTreeMap<Id, (Option<Id>, Components)>;

enum Heard {
    View(ToEngine),
    Command(Command, Option<u64>, Sender<Answer>),
    Client(Sender<FromEngine>),
}

struct World {
    scene: Scene,
    before_play: Option<Scene>,
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    /// The gesture of the last edit: the next one of the same is undone with it.
    gesture: Option<u64>,
    /// Entities to bring to the middle of the picture.
    focus: Vec<Id>,
    next: u64,
    status: Status,
    types: Vec<Type>,
}

fn types() -> Vec<Type> {
    let number = json!({"type": "number"});
    let list = |count: usize| json!({"type": "array", "prefixItems": vec![number.clone(); count]});
    let mut rotation = list(4);
    rotation["title"] = json!("Quat");
    let object = |fields: Value| json!({"type": "object", "properties": fields});
    let channels = object(json!({"red": number, "green": number, "blue": number, "alpha": number}));
    let color = json!({"oneOf": [object(json!({"Srgba": channels}))]});
    let white = json!({"Srgba": {"red": 1.0, "green": 1.0, "blue": 1.0, "alpha": 1.0}});
    let light = object(
        json!({"color": color, "illuminance": number, "shadow_maps_enabled": {"type": "boolean"}}),
    );
    let cuboid = json!({"Cuboid": {"size": [1.0, 1.0, 1.0]}});
    let rows = [
        ("Name", json!({"type": "string"}), json!("")),
        (
            "Transform",
            object(json!({"translation": list(3), "rotation": rotation, "scale": list(3)})),
            json!({"translation": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0, 1.0], "scale": [1.0, 1.0, 1.0]}),
        ),
        (
            "Shape",
            json!({"oneOf": [
                object(json!({"Cuboid": object(json!({"size": list(3)}))})),
                object(json!({"Sphere": object(json!({"radius": number}))}))]}),
            cuboid.clone(),
        ),
        (
            "Surface",
            object(json!({"base_color": color, "metallic": number, "roughness": number})),
            json!({"base_color": white, "metallic": 0.0, "roughness": 0.5}),
        ),
        ("Model", json!({"type": "string"}), json!("")),
        (
            "Script",
            object(json!({"file": {"type": "string"}})),
            json!({"file": ""}),
        ),
        (
            "RigidBody",
            json!({"oneOf": [{"const": "Dynamic"}, {"const": "Static"}, {"const": "Kinematic"}]}),
            json!("Dynamic"),
        ),
        (
            "DirectionalLight",
            light,
            json!({"color": white, "illuminance": 10000.0, "shadow_maps_enabled": false}),
        ),
        (
            "Camera3d",
            object(
                json!({"order": {"type": "integer"}, "depth_load": {"anyOf": [{"type": "null"}, number]}}),
            ),
            json!({"order": 0, "depth_load": null}),
        ),
    ];
    let row = |(name, schema, default): (&str, Value, Value)| Type {
        name: name.into(),
        schema,
        default,
    };
    rows.into_iter().map(row).collect()
}

impl World {
    fn new(scene: Option<PathBuf>) -> Self {
        let mut world = Self {
            scene: Scene::new(),
            before_play: None,
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
            focus: Vec::new(),
            next: 1,
            status: Status {
                mode: Mode::Edit,
                tick: 0,
                revision: 0,
                scene,
                unsaved: false,
                can_undo: false,
                can_redo: false,
                selected: Vec::new(),
                tool: Tool::Select,
                brush: Default::default(),
                steps: Default::default(),
                through: None,
                trusted: true,
            },
            types: types(),
        };
        let at = |x: f32, z: f32| json!({"translation": [x, 0.5, z]});
        let cuboid = json!({"Cuboid": {"size": [1.0, 1.0, 1.0]}});
        type Made<'a> = (&'a str, Option<u64>, &'a [(&'a str, Value)]);
        let rows: [Made; 7] = [
            ("Ground", None, &[("Transform", at(0., 0.))]),
            ("Crates", None, &[("Transform", at(2., 0.))]),
            (
                "Red Crate",
                Some(2),
                &[
                    ("Transform", at(-3., 1.)),
                    ("Shape", cuboid.clone()),
                    ("RigidBody", json!("Dynamic")),
                ],
            ),
            (
                "Blue Crate",
                Some(2),
                &[
                    ("Transform", at(1., -1.)),
                    ("Shape", cuboid.clone()),
                    ("Surface", json!({})),
                ],
            ),
            (
                "Lid",
                Some(4),
                &[("Transform", at(1.5, -1.5)), ("Shape", cuboid)],
            ),
            (
                "Sun",
                None,
                &[("Transform", at(-4., -3.)), ("DirectionalLight", json!({}))],
            ),
            (
                "Camera",
                None,
                &[("Transform", at(-1., 3.)), ("Camera3d", json!({}))],
            ),
        ];
        for (name, parent, components) in rows {
            let mut all = Components::from([("Name".into(), json!(name))]);
            all.extend(
                components
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.clone())),
            );
            world
                .edit(&Command::Spawn {
                    components: all,
                    parent: parent.map(Id),
                })
                .expect("the made-up scene");
        }
        world
    }

    /// A value with the fields it lacks from its type's default.
    fn whole(&self, name: &str, value: &Value) -> Tried<Value> {
        let found = self.types.iter().find(|known| known.name == name);
        let mut whole = found
            .ok_or_else(|| CommandError::NoType {
                name: name.into(),
                close: Vec::new(),
            })?
            .default
            .clone();
        match (whole.as_object_mut(), value.as_object()) {
            (Some(whole), Some(value)) if name != "Shape" => whole.extend(value.clone()),
            _ => whole = value.clone(),
        }
        Ok(whole)
    }

    fn entity(&mut self, id: Id) -> Tried<&mut (Option<Id>, Components)> {
        self.scene.get_mut(&id).ok_or(CommandError::NoEntity(id))
    }

    fn is_under(&self, id: Id, above: Id) -> bool {
        std::iter::successors(Some(id), |id| self.scene.get(id)?.0).any(|id| id == above)
    }

    fn edit(&mut self, edit: &Command) -> Answer {
        match edit {
            Command::Spawn { components, parent } => {
                let mut all =
                    Components::from([("Transform".into(), self.whole("Transform", &json!({}))?)]);
                for (name, value) in components {
                    all.insert(name.clone(), self.whole(name, value)?);
                }
                let id = Id(self.next);
                self.next += 1;
                self.scene.insert(id, (*parent, all));
                return Ok(Reply::Spawned(id));
            }
            Command::Despawn { id } => {
                self.entity(*id)?;
                let gone: Vec<Id> = self
                    .scene
                    .keys()
                    .copied()
                    .filter(|under| self.is_under(*under, *id))
                    .collect();
                self.scene.retain(|id, _| !gone.contains(id));
                self.status.selected.retain(|id| !gone.contains(id));
            }
            Command::Insert { id, components } => {
                for (name, value) in components {
                    let value = self.whole(name, value)?;
                    self.entity(*id)?.1.insert(name.clone(), value);
                }
            }
            Command::Remove { id, components } => {
                self.entity(*id)?
                    .1
                    .retain(|name, _| !components.contains(name));
            }
            Command::Set {
                id,
                component,
                path,
                value,
            } => {
                let whole = (self.entity(*id)?.1.get_mut(component))
                    .ok_or_else(|| CommandError::NoComponent(component.clone()))?;
                let field = path
                    .split('.')
                    .try_fold(whole, |value, step| value.get_mut(step));
                *field.ok_or_else(|| CommandError::BadValue(format!("no field {path}")))? =
                    value.clone();
            }
            Command::Reparent { id, parent } => {
                if parent.is_some_and(|parent| self.is_under(parent, *id)) {
                    return Err(CommandError::ParentLoop);
                }
                self.entity(*id)?.0 = *parent;
            }
            Command::Batch { edits } => {
                return edits
                    .iter()
                    .map(|edit| self.edit(edit))
                    .collect::<Result<_, _>>()
                    .map(Reply::Batch);
            }
            other => return Err(CommandError::NotAnEdit(format!("{other:?}"))),
        }
        Ok(Reply::Done)
    }

    fn travel(&mut self, back: bool) -> Answer {
        let (from, to) = match back {
            true => (&mut self.undo, &mut self.redo),
            false => (&mut self.redo, &mut self.undo),
        };
        let scene = from.pop().ok_or(CommandError::NoHistory)?;
        to.push(std::mem::replace(&mut self.scene, scene));
        self.gesture = None;
        self.status.revision += 1;
        self.status.unsaved = true;
        Ok(Reply::Done)
    }

    /// While the game runs, what falls slides.
    fn tick(&mut self) {
        self.status.tick += 1;
        for (_, components) in self.scene.values_mut() {
            if components.get("RigidBody") == Some(&json!("Dynamic")) {
                let x = &mut components.get_mut("Transform").expect("spawned with one")["translation"]
                    [0];
                *x = json!(x.as_f64().unwrap_or_default() + 0.01);
            }
        }
    }

    fn show(&self, id: Id, wanted: impl Fn(&String) -> bool) -> Option<Entity> {
        let (parent, components) = self.scene.get(&id)?;
        Some(Entity {
            id,
            parent: *parent,
            name: components
                .get("Name")
                .and_then(|name| Some(name.as_str()?.to_string())),
            components: (components.iter())
                .filter(|(name, _)| wanted(name))
                .map(|(n, v)| (n.clone(), v.clone()))
                .collect(),
            changed: Vec::new(),
        })
    }

    fn execute(&mut self, command: Command, gesture: Option<u64>) -> Answer {
        match command {
            Command::Status {} => return Ok(Reply::Status(self.status.clone())),
            Command::Scripts {} => return Ok(Reply::Scripts(Vec::new())),
            Command::Types {} => return Ok(Reply::Types(self.types.clone())),
            Command::Query { fetch, .. } => {
                let ids = self.scene.keys();
                return Ok(Reply::Entities(
                    ids.filter_map(|id| self.show(*id, |name| fetch.contains(name)))
                        .collect(),
                ));
            }
            Command::Get { id } => {
                return self
                    .show(id, |_| true)
                    .map(Reply::Entity)
                    .ok_or(CommandError::NoEntity(id));
            }
            Command::Undo {} => return self.travel(true),
            Command::Redo {} => return self.travel(false),
            Command::Play {} => {
                self.before_play.get_or_insert(self.scene.clone());
                self.status.mode = Mode::Playing;
            }
            Command::Pause {} => self.status.mode = Mode::Paused,
            Command::Step { ticks } => self.status.tick += u64::from(ticks),
            Command::Stop {} => {
                if let Some(scene) = self.before_play.take() {
                    self.scene = scene;
                }
                (self.status.mode, self.status.tick) = (Mode::Edit, 0);
                self.status.revision += 1;
            }
            Command::NewScene {} => {
                *self = Self {
                    scene: Scene::new(),
                    ..Self::new(None)
                };
            }
            Command::Open { path } => *self = Self::new(Some(path)),
            Command::Save { path } => {
                self.status.scene = path.or(self.status.scene.take());
                if self.status.scene.is_none() {
                    return Err(CommandError::NoPath);
                }
                self.status.unsaved = false;
            }
            Command::Select { ids } => self.status.selected = ids,
            Command::Focus { ids } => self.focus = ids,
            Command::UseTool { tool } => self.status.tool = tool,
            Command::UseBrush {
                brush,
                radius,
                strength,
            } => {
                self.status.tool = Tool::Sculpt;
                self.status.brush = Stroke {
                    brush,
                    radius,
                    strength,
                };
            }
            Command::Quit {} => process::exit(0),
            edit => {
                let before = self.scene.clone();
                let answer = self.edit(&edit);
                if answer.is_err() {
                    self.scene = before;
                    return answer;
                }
                self.status.revision += 1;
                // Stop takes back what a running game's scene went through.
                if self.before_play.is_none() {
                    if gesture.is_none() || gesture != self.gesture {
                        self.undo.push(before);
                    }
                    self.gesture = gesture;
                    self.redo.clear();
                    self.status.unsaved = true;
                }
                return answer;
            }
        }
        Ok(Reply::Done)
    }

    fn position(&self, id: Id) -> [f32; 2] {
        let steps = std::iter::successors(Some(id), |id| self.scene.get(id)?.0);
        steps.fold([0., 0.], |[x, z], id| {
            let at = &self.scene[&id].1["Transform"]["translation"];
            let part = |index: usize| at[index].as_f64().unwrap_or_default() as f32;
            [x + part(0), z + part(2)]
        })
    }
}

type Tried<T> = Result<T, CommandError>;

struct Picture {
    ring: u32,
    size: (u32, u32),
    buffers: Vec<(File, bool)>,
    /// How far the scene is dragged.
    offset: [f32; 2],
}

impl Picture {
    fn resize(&mut self, socket: &Socket, width: u32, height: u32) -> io::Result<()> {
        self.ring += 1;
        self.size = (width, height);
        let buffer = |_| {
            let file = rustix::fs::memfd_create("stand-in", rustix::fs::MemfdFlags::CLOEXEC)?;
            Ok((File::from(file), true))
        };
        self.buffers = (0..RING).map(buffer).collect::<io::Result<_>>()?;
        let ring = ToEditor::Ring {
            ring: self.ring,
            width,
            height,
            fourcc: 0,
            modifier: PLAIN_MEMORY,
            layouts: vec![
                Layout {
                    offset: 0,
                    stride: width * 4
                };
                RING
            ],
        };
        let fds: Vec<_> = self.buffers.iter().map(|(file, _)| file.as_fd()).collect();
        socket.send(&ring, &fds)
    }

    /// Where an entity's square has its middle, in pixels.
    fn middle(&self, [x, z]: [f32; 2]) -> [f32; 2] {
        let (width, height) = self.size;
        [
            width as f32 / 2. + x * ZOOM + self.offset[0],
            height as f32 / 2. + z * ZOOM + self.offset[1],
        ]
    }

    fn draw(&mut self, world: &World, socket: &Socket, input_seq: u64) -> io::Result<()> {
        let Some(slot) = self.buffers.iter().position(|(_, free)| *free) else {
            return Ok(());
        };
        let (width, height) = self.size;
        let mut rows = vec![0u8; (width * height * 4) as usize];
        let playing = world.status.mode == Mode::Playing;
        for (index, pixel) in rows.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index as u32 % width, index as u32 / width);
            let line = |at: u32, by: f32| (at as f32 - by).rem_euclid(ZOOM) < 1.;
            let grid = line(x, self.offset[0]) || line(y, self.offset[1]);
            let shade = if grid { 74 } else { 52 };
            *pixel = [
                shade + 6,
                shade,
                if playing { shade + 24 } else { shade },
                255,
            ];
        }
        for id in world.scene.keys() {
            let [x, y] = self.middle(world.position(*id));
            let selected = world.status.selected.contains(id);
            let color = if selected {
                [40, 160, 255, 255]
            } else {
                [90 + (id.0 * 37 % 120) as u8, 130, 150, 255]
            };
            let half = ZOOM * 0.4;
            for row in (y - half).max(0.) as u32..((y + half).max(0.) as u32).min(height) {
                let from = (x - half).clamp(0., width as f32) as u32;
                let to = (x + half).clamp(0., width as f32) as u32;
                let line = (row * width + from) as usize * 4..(row * width + to) as usize * 4;
                for pixel in rows[line].as_chunks_mut::<4>().0 {
                    *pixel = color;
                }
            }
        }
        self.buffers[slot].0.write_all_at(&rows, 0)?;
        self.buffers[slot].1 = false;
        socket.send(
            &ToEditor::Frame {
                ring: self.ring,
                slot,
                input_seq,
                finish_us: 0,
            },
            &[],
        )
    }
}

/// Takes clients. Each has a thread that reads and one that writes.
fn serve(listener: UnixListener, heard: Sender<Heard>) -> io::Result<()> {
    for stream in listener.incoming() {
        let (mut outgoing, heard) = (stream?, heard.clone());
        let mut incoming = BufReader::new(outgoing.try_clone()?);
        let (outbox, messages) = mpsc::channel();
        let _ = heard.send(Heard::Client(outbox.clone()));
        thread::spawn(move || {
            messages
                .iter()
                .try_for_each(|message: FromEngine| write_message(&mut outgoing, &message))
        });
        thread::spawn(move || {
            while let Ok(Some(Request {
                number,
                command,
                gesture,
            })) = read_message(&mut incoming)
            {
                let (sender, answer) = mpsc::channel();
                let _ = heard.send(Heard::Command(command, gesture, sender));
                let Ok(result) = answer.recv() else { return };
                let _ = outbox.send(FromEngine::Answer { number, result });
            }
        });
    }
    Ok(())
}

fn run(world: &mut World, socket: &Socket, heard: &Receiver<Heard>) -> io::Result<()> {
    let mut clients: Vec<Sender<FromEngine>> = Vec::new();
    let mut picture = Picture {
        ring: 0,
        size: (0, 0),
        buffers: Vec::new(),
        offset: [0., 0.],
    };
    let (mut pointer, mut pressed, mut newest) = ([0., 0.], None::<[f32; 2]>, 0);
    let mut told = world.status.clone();
    let tell = |clients: &mut Vec<Sender<FromEngine>>, event: Event| {
        clients.retain(|client| client.send(FromEngine::News(event.clone())).is_ok());
    };
    loop {
        thread::sleep(Duration::from_millis(16));
        for heard in heard.try_iter() {
            match heard {
                Heard::Client(client) => {
                    clients.push(client);
                    let lines = [
                        (Level::Info, "stand_in", "Seven entities, none of them real"),
                        (
                            Level::Warn,
                            "scripts/door.ts",
                            "`open` was called on a door that is open already; the second call does nothing, but it costs a tick and may hide a mistake in who opens it",
                        ),
                        (
                            Level::Error,
                            "bevy_asset::server",
                            "Path not found: assets/models/tree.glb",
                        ),
                    ];
                    for (level, from, text) in lines {
                        tell(
                            &mut clients,
                            Event::Log(Log {
                                level,
                                from: from.into(),
                                text: text.into(),
                            }),
                        );
                    }
                }
                Heard::Command(command, gesture, answer) => {
                    tell(
                        &mut clients,
                        Event::Log(Log {
                            level: Level::Info,
                            from: "stand_in".into(),
                            text: match gesture {
                                Some(gesture) => format!("{command:?} in gesture {gesture}"),
                                None => format!("{command:?}"),
                            },
                        }),
                    );
                    let _ = answer.send(world.execute(command, gesture));
                }
                Heard::View(ToEngine::Quit) => return Ok(()),
                Heard::View(ToEngine::Release { ring, slot }) => {
                    if ring == picture.ring {
                        picture.buffers[slot].1 = true;
                    }
                }
                Heard::View(ToEngine::Input { seq, input }) => {
                    newest = seq;
                    match input {
                        Input::Resize { width, height } => picture.resize(socket, width, height)?,
                        Input::PointerMove { x, y } => {
                            if pressed.is_some() {
                                picture.offset[0] += x - pointer[0];
                                picture.offset[1] += y - pointer[1];
                            }
                            pointer = [x, y];
                        }
                        // Any button drags the scene, and the left one chooses.
                        Input::PointerButton {
                            x,
                            y,
                            pressed: true,
                            ..
                        } => pressed = Some([x, y]),
                        Input::PointerButton {
                            button,
                            x,
                            y,
                            pressed: false,
                        } => {
                            if pressed.take() == Some([x, y]) && button == Button::Left {
                                let hit = world.scene.keys().rev().copied().find(|id| {
                                    let [cx, cy] = picture.middle(world.position(*id));
                                    (cx - x).abs().max((cy - y).abs()) < ZOOM * 0.4
                                });
                                world.status.selected = hit.into_iter().collect();
                            }
                        }
                        Input::Wheel { .. } | Input::Key { .. } => {}
                    }
                }
            }
        }
        if world.status.mode == Mode::Playing {
            world.tick();
        }
        if !world.focus.is_empty() {
            let ids = std::mem::take(&mut world.focus);
            let places: Vec<_> = ids.iter().map(|id| world.position(*id)).collect();
            let middle =
                |axis: usize| places.iter().map(|at| at[axis]).sum::<f32>() / places.len() as f32;
            picture.offset = [-middle(0) * ZOOM, -middle(1) * ZOOM];
        }
        world.status.can_undo = !world.undo.is_empty();
        world.status.can_redo = !world.redo.is_empty();
        let same_but_tick = Status {
            tick: told.tick,
            ..world.status.clone()
        } == told;
        if !same_but_tick {
            told = world.status.clone();
            tell(&mut clients, Event::Changed(told.clone()));
        }
        if picture.ring > 0 {
            picture.draw(world, socket, newest)?;
        }
    }
}

fn main() -> io::Result<()> {
    let mut words = env::args_os().skip(1);
    if words.next().is_none_or(|word| word != "--view") {
        eprintln!("usage: stand-in --view [<scene file>], with the view's socket as stdin");
        process::exit(2);
    }
    let socket = Arc::new(Socket::from_stdin()?);
    let path = engine_socket(process::id())?;
    let listener = UnixListener::bind(&path)?;
    let (sender, heard) = mpsc::channel();
    let (view, commands) = (sender.clone(), sender);
    let reader = socket.clone();
    thread::spawn(move || {
        while let Ok(Some((message, _))) = reader.receive() {
            if view.send(Heard::View(message)).is_err() {
                return;
            }
        }
        // The editor is gone.
        let _ = view.send(Heard::View(ToEngine::Quit));
    });
    thread::spawn(move || serve(listener, commands));
    socket.send(&ToEditor::Ready, &[])?;
    let ran = run(
        &mut World::new(words.next().map(PathBuf::from)),
        &socket,
        &heard,
    );
    std::fs::remove_file(path)?;
    ran
}
