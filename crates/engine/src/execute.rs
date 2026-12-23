//! The one way commands reach the world. They wait in one line, whoever sent them, and each is finished before the next
//! begins, so every command sees the world as those before it left it.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use locus_protocol::{Command, CommandError, Id, Reply, Status, Tool, Type};

use crate::author::Authored;
use crate::edit::{self, Gesture, History, Record};
use crate::ids::Ids;
use crate::look::{self, Selection};
use crate::mode::{self, Game, Order};
use crate::picture::Picture;
use crate::scene::{self, SceneFile};
use crate::schema::schema;
use crate::shape::Loading;
use crate::{TICK_HZ, gizmo, input, pointer};

pub type Answer = Result<Reply, CommandError>;
/// Where an answer goes.
pub type Caller = Box<dyn FnOnce(Answer) + Send + Sync>;

struct Asked {
    command: Command,
    gesture: Option<Gesture>,
    caller: Caller,
}

/// The line of commands. Any thread may add to it.
#[derive(Resource, Clone, Default)]
pub struct Inbox(Arc<(Mutex<VecDeque<Asked>>, Condvar)>);

impl Inbox {
    pub fn push(&self, command: Command, gesture: Option<Gesture>, caller: Caller) {
        let asked = Asked {
            command,
            gesture,
            caller,
        };
        self.0
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(asked);
        self.0.1.notify_all();
    }

    fn pop(&self) -> Option<Asked> {
        self.0
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }

    fn len(&self) -> usize {
        self.0
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Returns when a command waits, or at `until`.
    pub fn wait(&self, until: Instant) {
        let line = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        let left = until.saturating_duration_since(Instant::now());
        drop(
            self.0
                .1
                .wait_timeout_while(line, left, |line| line.is_empty()),
        );
    }
}

/// A command that is not finished within its first frame.
enum Job {
    Stepping {
        left: u32,
    },
    /// Waits until all that follows from earlier commands (places in the world, loaded models) is worked out.
    Settling(Command),
    Picture(Picture),
}

enum Progress {
    Done(Answer),
    /// To be gone on with in the next frame.
    Later(Job),
}

#[derive(Resource, Default)]
struct Desk {
    job: Option<(Job, Caller)>,
    /// The `moment` of the world for which Bevy has worked out what follows from it. It does that late in each frame.
    settled: Option<(u64, u64)>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Inbox>()
        .init_resource::<Desk>()
        // Before the game's own code, and early enough to be in this frame's picture.
        .add_systems(PreUpdate, work)
        .add_systems(Last, |world: &mut World| {
            let now = moment(world);
            world.resource_mut::<Desk>().settled = Some(now);
        });
}

/// Carries out the waiting commands, as far as this frame goes.
fn work(world: &mut World) {
    let mut current = world.resource_mut::<Desk>().job.take();
    let inbox = world.resource::<Inbox>().clone();
    // Those that come while these are done wait for the next frame, or a busy client could stop the engine.
    let mut turns = inbox.len();
    loop {
        let (progress, caller) = match current.take() {
            Some((job, caller)) => (go_on(world, job), caller),
            None if turns == 0 => return,
            None => {
                turns -= 1;
                let Some(Asked {
                    command,
                    gesture,
                    caller,
                }) = inbox.pop()
                else {
                    return;
                };
                (execute(world, command, gesture), caller)
            }
        };
        match progress {
            Progress::Done(answer) => caller(answer),
            Progress::Later(job) => {
                world.resource_mut::<Desk>().job = Some((job, caller));
                return;
            }
        }
    }
}

/// Differs whenever the scene does.
fn moment(world: &World) -> (u64, u64) {
    (
        world.resource::<History>().revision,
        world.resource::<Game>().tick(),
    )
}

fn go_on(world: &mut World, job: Job) -> Progress {
    match job {
        Job::Stepping { left } => step(world, left),
        Job::Settling(command) => observe(world, command),
        Job::Picture(picture) => match picture.go_on(world) {
            Ok(answer) => Progress::Done(answer),
            Err(picture) => Progress::Later(Job::Picture(picture)),
        },
    }
}

fn step(world: &mut World, ticks: u32) -> Progress {
    /// The longest stretch of ticks in one frame. A long Step must not look like a hang to an editor that waits for
    /// frames. How the ticks are cut up makes no difference to them.
    const STRETCH: Duration = Duration::from_millis(50);
    let start = Instant::now();
    for done in 0..ticks {
        if start.elapsed() > STRETCH {
            mode::finish_easing(world);
            return Progress::Later(Job::Stepping { left: ticks - done });
        }
        mode::tick(world);
    }
    mode::finish_easing(world);
    Progress::Done(Ok(Reply::Done))
}

/// Answers a command that depends on where things are seen, once that is settled.
fn observe(world: &mut World, command: Command) -> Progress {
    let mut loading = world.query_filtered::<(), With<Loading>>();
    let settled = world.resource::<Desk>().settled == Some(moment(world));
    if !settled || loading.iter(world).next().is_some() {
        return Progress::Later(Job::Settling(command));
    }
    Progress::Done(match command {
        Command::Pick { x, y } => look::pick(world, vec2(x, y)).map(Reply::Picked),
        Command::Look { from } => look::look(world, from).map(Reply::Seen),
        Command::Cast { from, direction } => {
            look::cast(world, from.into(), direction.into()).map(Reply::Hit)
        }
        Command::Focus { ids } => pointer::focus(world, &ids).map(|()| Reply::Done),
        Command::Screenshot { path, from } => match Picture::start(world, path, from) {
            Ok(picture) => return Progress::Later(Job::Picture(picture)),
            Err(error) => Err(error),
        },
        _ => unreachable!("execute sends only the commands above here"),
    })
}

/// Every command is a row here. One that fails has changed nothing.
fn execute(world: &mut World, command: Command, gesture: Option<Gesture>) -> Progress {
    let mode = world.resource::<Game>().mode();
    if mode::edit_only(&command) && mode != locus_protocol::Mode::Edit {
        return Progress::Done(Err(CommandError::WrongMode(mode)));
    }
    if !only_looks(&command) {
        gizmo::let_go(world);
    }
    let done = |result: Result<(), CommandError>| result.map(|()| Reply::Done);
    let go = |world: &mut World, order| done(mode::transition(world, order));
    Progress::Done(match command {
        Command::Status {} => Ok(Reply::Status(status(world))),
        Command::Types {} => Ok(Reply::Types(types(world))),
        Command::Query {
            with,
            without,
            fetch,
        } => query(world, &with, &without, &fetch),
        Command::Get { id } => {
            let found = edit::read(world, id).ok_or(CommandError::NoEntity(id));
            found.map(|record| Reply::Entity(edit::show(id, record, |_| true)))
        }
        Command::Spawn { .. }
        | Command::Despawn { .. }
        | Command::Insert { .. }
        | Command::Remove { .. }
        | Command::Set { .. }
        | Command::Reparent { .. }
        | Command::Batch { .. } => edit::perform(world, &command, gesture),
        Command::Undo {} => edit::undo(world),
        Command::Redo {} => edit::redo(world),
        Command::Play {} => go(world, Order::Play),
        Command::Pause {} => go(world, Order::Pause),
        Command::Stop {} => go(world, Order::Stop),
        Command::Step { ticks } => match step_limit(ticks).and_then(|()| go(world, Order::Step)) {
            Ok(_) => return step(world, ticks),
            Err(error) => Err(error),
        },
        Command::Hold {
            keys,
            buttons,
            pointer,
        } => done(input::hold(world, &keys, &buttons, pointer)),
        Command::NewScene {} => {
            scene::new(world);
            Ok(Reply::Done)
        }
        Command::Open { path } => done(scene::open(world, &path)),
        Command::Save { path } => done(scene::save(world, path.as_deref())),
        Command::Select { ids } => done(look::select(world, ids)),
        Command::UseTool { tool } => {
            world.insert_resource(Using(tool));
            Ok(Reply::Done)
        }
        Command::Focus { .. }
        | Command::Pick { .. }
        | Command::Look { .. }
        | Command::Cast { .. }
        | Command::Screenshot { .. } => {
            return observe(world, command);
        }
        Command::Quit {} => {
            world.write_message(AppExit::Success);
            Ok(Reply::Done)
        }
    })
}

/// Commands that leave the scene and the tools as they are, so they don't end a drag of the gizmo.
fn only_looks(command: &Command) -> bool {
    matches!(
        command,
        Command::Status {}
            | Command::Types {}
            | Command::Query { .. }
            | Command::Get { .. }
            | Command::Pick { .. }
            | Command::Look { .. }
            | Command::Cast { .. }
            | Command::Screenshot { .. }
            | Command::Hold { .. }
            | Command::Quit {}
    )
}

/// No other command is heard while a Step runs, so one can't be for ever.
fn step_limit(ticks: u32) -> Result<(), CommandError> {
    const MOST: u32 = 3600 * TICK_HZ as u32;
    match ticks {
        0..=MOST => Ok(()),
        _ => Err(CommandError::BadValue(format!(
            "at most {MOST} ticks at once, an hour of the game"
        ))),
    }
}

/// What dragging the gizmo does.
#[derive(Resource)]
pub struct Using(pub Tool);

impl Default for Using {
    fn default() -> Self {
        Self(Tool::Select)
    }
}

pub fn status(world: &World) -> Status {
    let game = world.resource::<Game>();
    let history = world.resource::<History>();
    let editing = game.mode() == locus_protocol::Mode::Edit;
    Status {
        mode: game.mode(),
        tick: game.tick(),
        revision: history.revision,
        scene: world.resource::<SceneFile>().0.clone(),
        unsaved: history.unsaved(),
        can_undo: editing && history.can_undo(),
        can_redo: editing && history.can_redo(),
        selected: world.resource::<Selection>().0.clone(),
        tool: world.resource::<Using>().0,
    }
}

fn types(world: &World) -> Vec<Type> {
    let registry = world.resource::<AppTypeRegistry>().read();
    let kinds = world.resource::<Authored>().kinds().iter();
    let mut types: Vec<_> = kinds
        .map(|kind| Type {
            name: kind.name.into(),
            schema: schema(&registry, kind.type_id),
            default: kind.default_json(&registry),
        })
        .collect();
    types.sort_by(|a, b| a.name.cmp(&b.name));
    types
}

fn query(world: &World, with: &[String], without: &[String], fetch: &[String]) -> Answer {
    let kinds = world.resource::<Authored>();
    let names = |names: &[String]| {
        names
            .iter()
            .map(|name| Ok(kinds.find(name)?.name))
            .collect::<Result<Vec<_>, CommandError>>()
    };
    let (with, without, fetch) = (names(with)?, names(without)?, names(fetch)?);
    let fits = |(_, record): &(Id, Record)| {
        with.iter()
            .all(|name| record.components.contains_key(*name))
            && !without
                .iter()
                .any(|name| record.components.contains_key(*name))
    };
    let all = world.resource::<Ids>().all().into_iter();
    let found = all
        .filter_map(|id| Some((id, edit::read(world, id)?)))
        .filter(fits);
    Ok(Reply::Entities(
        found
            .map(|(id, record)| edit::show(id, record, |name| fetch.contains(&name)))
            .collect(),
    ))
}
