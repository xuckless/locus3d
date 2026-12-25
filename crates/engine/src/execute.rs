//! The one way commands reach the world. They wait in one line, whoever sent them, and each is finished before the next
//! begins, so every command sees the world as those before it left it.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use locus_protocol::{
    Command, CommandError, Hit, Id, Mode, Picked, Reply, Status, Stroke, Tool, Type, View,
    Viewpoint,
};

use crate::afar::Gallery;
use crate::animation::pose::{self, Posed};
use crate::animation::posing;
use crate::author::Authored;
use crate::behaviour::Tree;
use crate::cooked;
use crate::edit::{self, Gesture, History};
use crate::film::{self, Film};
use crate::graph::Graph;
use crate::look::{self, Selection};
use crate::mode::{self, Game, Order};
use crate::origin::Origin;
use crate::picture::Picture;
use crate::scene::{self, SceneFile};
use crate::schema::schema;
use crate::shots::{self, Framing};
use crate::terrain::{Along, patches};
use crate::timeline::{self, Keyed, Shown};
use crate::{
    TICK_HZ, action, brush, cameras, cells, data_file, effect, environment, gizmo, input, instance,
    interface, kit, making, material, mind, model, nav, pointer, preview, replay, saves, script,
    signal, sound, terrain, trust, words,
};

pub type Answer = Result<Reply, CommandError>;
/// Where an answer goes.
pub type Caller = Box<dyn FnOnce(Answer) + Send + Sync>;

struct Asked {
    /// Who asks: their commands are carried out in the order they came.
    client: u64,
    command: Command,
    gesture: Option<Gesture>,
    caller: Caller,
}

#[derive(Default)]
struct Line {
    asked: VecDeque<Asked>,
    /// Some came since the line was last gone through.
    new: bool,
}

/// The line of commands. Any thread may add to it.
#[derive(Resource, Clone, Default)]
pub struct Inbox(Arc<(Mutex<Line>, Condvar)>);

impl Inbox {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, client: u64, command: Command, gesture: Option<Gesture>, caller: Caller) {
        let mut line = self.line();
        line.asked.push_back(Asked {
            client,
            command,
            gesture,
            caller,
        });
        line.new = true;
        self.0.1.notify_all();
    }

    /// Takes the first that does not have to wait. One that does holds up its own client and lets the others by.
    fn pop(&self, mut waits: impl FnMut(&Command) -> bool) -> Option<Asked> {
        let mut line = self.line();
        let mut held = Vec::new();
        let place = line.asked.iter().position(|asked| {
            let stays = held.contains(&asked.client) || waits(&asked.command);
            if stays {
                held.push(asked.client);
            }
            !stays
        })?;
        line.asked.remove(place)
    }

    /// Goes through the line anew. Returns how many are in it.
    fn turn(&self) -> usize {
        let mut line = self.line();
        line.new = false;
        line.asked.len()
    }

    /// Has the next frame begin at once.
    pub fn hurry(&self) {
        self.line().new = true;
    }

    /// Returns when a new command waits, or at `until`.
    pub fn wait(&self, until: Instant) {
        let left = until.saturating_duration_since(Instant::now());
        drop((self.0.1).wait_timeout_while(self.line(), left, |line| !line.new));
    }
}

/// A command that is not finished within its first frame.
enum Job {
    Stepping {
        left: u32,
        then: Then,
    },
    /// Waits until all that follows from earlier commands (places in the world, loaded models) is worked out.
    Settling(Command),
    Picture(Picture),
    Film(Box<Film>),
}

/// What comes after the last tick of a Step.
#[derive(Clone, Copy)]
enum Then {
    Answer,
    /// It was a whole replay.
    Compare,
}

enum Progress {
    Done(Answer),
    /// To be gone on with in the next frame.
    Later(Job),
    /// To be begun again, with this command, when it no longer has to wait.
    Again(Command),
}

#[derive(Resource, Default)]
struct Desk {
    job: Option<(Job, u64, Caller)>,
    /// The `moment` of the world for which Bevy has worked out what follows from it. It does that late in each frame.
    settled: Option<Moment>,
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
pub fn work(world: &mut World) {
    saves::settle(world);
    replay::settle(world);
    let mut current = world.resource_mut::<Desk>().job.take();
    let inbox = world.resource::<Inbox>().clone();
    // Those that come while these are done wait for the next frame, or a busy client could stop the engine.
    let mut turns = inbox.turn();
    loop {
        let (progress, client, caller) = match current.take() {
            Some((job, client, caller)) => (go_on(world, job), client, caller),
            None if turns == 0 => return,
            None => {
                turns -= 1;
                let Some(Asked {
                    client,
                    command,
                    gesture,
                    caller,
                }) = inbox.pop(|command| waits(world, command))
                else {
                    return;
                };
                (execute(world, command, gesture), client, caller)
            }
        };
        match progress {
            Progress::Done(answer) => caller(answer),
            Progress::Later(job) => {
                world.resource_mut::<Desk>().job = Some((job, client, caller));
                return;
            }
            Progress::Again(command) => inbox.line().asked.push_front(Asked {
                client,
                command,
                gesture: None,
                caller,
            }),
        }
    }
}

/// Whether a command has to wait for what is made in the background: scripts, the picture of a file, the ground.
fn waits(world: &mut World, command: &Command) -> bool {
    match command {
        Command::Step { .. } | Command::Film { .. } => {
            world.resource::<Game>().mode() == Mode::Paused && !script::ready(world)
        }
        Command::Scripts {} | Command::Connections {} | Command::Behaviours {} => {
            !script::checked(world)
        }
        Command::Preview { file } => !preview::ready(world, file),
        Command::Questions { wait } => *wait && mind::waits(world),
        Command::ModelsMade { wait } => *wait && making::waits(world),
        // Else the same question would have another answer a moment later.
        Command::Query { .. } => cells::are_coming(world),
        Command::Sculpt { id, .. } | Command::SplitTerrain { id, .. } => {
            brush::waits(world) || terrain::waits(world, *id)
        }
        // What was done by hand before it comes first.
        _ => !only_looks(command) && brush::waits(world),
    }
}

/// Differs whenever the scene does, or what its models look like.
type Moment = [u64; 5];

fn moment(world: &World) -> Moment {
    [
        world.resource::<History>().revision,
        world.resource::<Game>().tick(),
        world.resource::<model::Looks>().given,
        world.resource::<Posed>().changes + world.resource::<Shown>().changes,
        interface::stood(world),
    ]
}

fn go_on(world: &mut World, job: Job) -> Progress {
    match job {
        Job::Stepping { left, then } => step(world, left, then),
        Job::Settling(command) => observe(world, command),
        Job::Picture(picture) => match picture.go_on(world) {
            Ok(answer) => {
                world.resource_mut::<Gallery>().also = None;
                Progress::Done(answer)
            }
            Err(picture) => Progress::Later(Job::Picture(picture)),
        },
        Job::Film(film) => match film.go_on(world) {
            Ok(answer) => Progress::Done(answer),
            Err(film) => Progress::Later(Job::Film(film)),
        },
    }
}

fn step(world: &mut World, ticks: u32, then: Then) -> Progress {
    match run(world, ticks, |_| {}) {
        Ran::All => Progress::Done(match then {
            Then::Answer => Ok(Reply::Done),
            Then::Compare => replay::compare(world).map(Reply::Replayed),
        }),
        Ran::Unscripted(left) if matches!(then, Then::Answer) => {
            Progress::Again(Command::Step { ticks: left })
        }
        Ran::Some(left) | Ran::Unscripted(left) => Progress::Later(Job::Stepping { left, then }),
    }
}

/// How far some ticks came in one frame, with those that are left.
pub enum Ran {
    All,
    Some(u32),
    /// A script that came into use is still to be built.
    Unscripted(u32),
}

/// Runs ticks as far as one frame goes, with `after` at the end of each. The world is left showing the end of the last.
pub fn run(world: &mut World, ticks: u32, mut after: impl FnMut(&mut World)) -> Ran {
    /// The longest stretch of ticks in one frame. A long Step must not look like a hang to an editor that waits for
    /// frames. How the ticks are cut up makes no difference to them.
    const STRETCH: Duration = Duration::from_millis(50);
    // Particles that are ready only some frames later would be others than in the last run.
    if !effect::is_ready(world) {
        world.resource::<Inbox>().hurry();
        return Ran::Some(ticks);
    }
    let start = Instant::now();
    for done in 0..ticks {
        let left = ticks - done;
        // Particles and recordings go on by frames, so each tick gets one.
        // Where something can be pressed is worked out by frames too.
        let is_live = interface::is_live(world);
        let is_laid = !is_live
            || world.resource::<Desk>().settled == Some(moment(world)) && interface::settle(world);
        let is_shown =
            !is_laid || done > 0 && (effect::is_drawn(world) || sound::is_recorded(world));
        if is_shown {
            world.resource::<Inbox>().hurry();
        }
        if is_shown || start.elapsed() > STRETCH {
            mode::finish_easing(world);
            return Ran::Some(left);
        }
        replay::prompt(world);
        // One may have come into use in the last tick.
        if !script::ready(world) {
            mode::finish_easing(world);
            return Ran::Unscripted(left);
        }
        mode::tick(world);
        saves::settle(world);
        after(world);
    }
    mode::finish_easing(world);
    Ran::All
}

/// Answers a command that depends on where things are seen, once that is settled.
fn observe(world: &mut World, command: Command) -> Progress {
    let settled = world.resource::<Desk>().settled == Some(moment(world));
    if let Command::Screenshot { from, camera, .. } = &command {
        let through = camera.and_then(|camera| cameras::of(world, camera).ok());
        let through = through.map(|camera| cameras::place(world, camera).translation());
        let through = through.map(|eye| eye + world.resource::<Origin>().0);
        let eye = from.as_ref().map(|from| from.eye.into());
        world.resource_mut::<Gallery>().also = eye.or(through);
    }
    let is_there = cells::settle(world, &command)
        && model::settle(world)
        && material::settle(world)
        && terrain::settle(world)
        && !brush::waits(world)
        && environment::is_there(world.resource())
        && interface::settle(world)
        && (!asks_for_ways(&command) || nav::settle(world))
        && (!is_drawn(&command)
            || cooked::settle(world) && patches::settle(world) && cells::far::settle(world));
    if !is_there || !settled {
        return Progress::Later(Job::Settling(command));
    }
    let origin = world.resource::<Origin>().0;
    let to_here = |place: [f32; 3]| (Vec3::from(place) - origin).to_array();
    let to_world = |place: [f32; 3]| (Vec3::from(place) + origin).to_array();
    let viewpoint = |from: Viewpoint| Viewpoint {
        eye: to_here(from.eye),
        at: to_here(from.at),
    };
    Progress::Done(match command {
        Command::Pick { x, y } => look::pick(world, vec2(x, y)).map(|picked| {
            Reply::Picked(picked.map(|picked| Picked {
                point: to_world(picked.point),
                ..picked
            }))
        }),
        Command::Look { from, camera } => {
            look::look(world, from.map(viewpoint), camera).map(Reply::Seen)
        }
        Command::Frame {
            id,
            on,
            shot,
            around,
            above,
            over,
        } => {
            let framing = Framing {
                on: &on,
                shot,
                around,
                above,
                over,
            };
            shots::frame(world, id, framing).map(Reply::Framed)
        }
        Command::PutDown { ids } => kit::put_down(world, &ids).map(|()| Reply::Done),
        Command::Pack { ids, file } => kit::pack(world, &ids, &file),
        Command::Cast { from, direction } => {
            let hit = look::cast(world, to_here(from).into(), direction.into());
            hit.map(|hit| {
                Reply::Hit(hit.map(|hit| Hit {
                    point: to_world(hit.point),
                    ..hit
                }))
            })
        }
        Command::Interface {} => Ok(Reply::Interface(interface::list(world))),
        Command::Focus { ids } => pointer::focus(world, &ids).map(|()| Reply::Done),
        Command::Navmeshes {} => Ok(Reply::Navmeshes(nav::list(world))),
        Command::Path { from, to, navmesh } => {
            let ends = [from, to].map(|end| to_here(end).into());
            nav::path(world, ends, navmesh).map(|mut path| {
                for at in &mut path.points {
                    at.point = to_world(at.point);
                }
                Reply::Path(path)
            })
        }
        Command::Screenshot { path, from, camera } => {
            match Picture::start(world, path, from.map(viewpoint), camera) {
                Ok(picture) => return Progress::Later(Job::Picture(picture)),
                Err(error) => {
                    world.resource_mut::<Gallery>().also = None;
                    Err(error)
                }
            }
        }
        Command::Film {
            id,
            path,
            ticks,
            every,
            views,
            size,
            with,
        } => {
            let views = views.into_iter().map(|view| match view {
                View::From(from) => View::From(viewpoint(from)),
                named => named,
            });
            let order = film::Order {
                id,
                path,
                ticks,
                every,
                views: views.collect(),
                size: size.into(),
                with,
            };
            match Film::start(world, order) {
                Ok(film) => return Progress::Later(Job::Film(Box::new(film))),
                Err(error) => Err(error),
            }
        }
        _ => unreachable!("execute sends only the commands above here"),
    })
}

/// Whether a command takes pictures, for which all has to be as fine as it gets.
fn is_drawn(command: &Command) -> bool {
    match command {
        Command::Screenshot { .. } => true,
        Command::Film { views, .. } => !views.is_empty(),
        _ => false,
    }
}

/// Whether a command waits for the navmeshes too.
fn asks_for_ways(command: &Command) -> bool {
    matches!(command, Command::Navmeshes {} | Command::Path { .. })
}

/// What goes into a game from outside, beside the keys. A recorded game has them too.
fn is_input(command: &Command) -> bool {
    matches!(
        command,
        Command::Spawn { .. }
            | Command::Despawn { .. }
            | Command::Insert { .. }
            | Command::Remove { .. }
            | Command::Set { .. }
            | Command::Animate { .. }
            | Command::Revert { .. }
            | Command::Reparent { .. }
            | Command::Batch { .. }
            | Command::Emit { .. }
            | Command::Ask { .. }
            | Command::Burst { .. }
            | Command::PlaySound { .. }
            | Command::SetVolume { .. }
            | Command::UseContext { .. }
            | Command::Press { .. }
            | Command::UseLanguage { .. }
            | Command::Hold { .. }
            | Command::SaveGame { .. }
            | Command::LoadGame { .. }
            | Command::DeleteGame { .. }
    )
}

/// Carries out a command of a recorded game, or one that is part of another.
pub fn repeat(world: &mut World, command: Command) {
    execute(world, command, None);
}

/// Every command is a row here. One that fails has changed nothing.
fn execute(world: &mut World, command: Command, gesture: Option<Gesture>) -> Progress {
    let mode = world.resource::<Game>().mode();
    if mode::edit_only(&command) && mode != Mode::Edit {
        return Progress::Done(Err(CommandError::WrongMode(mode)));
    }
    if !only_looks(&command) {
        gizmo::let_go(world);
    }
    if is_input(&command) {
        // Also one that will fail: it does so again.
        replay::note(world, &command);
    }
    let done = |result: Result<(), CommandError>| result.map(|()| Reply::Done);
    let go = |world: &mut World, order| done(mode::transition(world, order));
    Progress::Done(match command {
        Command::Status {} => Ok(Reply::Status(status(world))),
        Command::Types {} => Ok(Reply::Types(types(world))),
        Command::Scripts {} => Ok(Reply::Scripts(script::list(world))),
        Command::Connections {} => Ok(Reply::Connections(script::connections(world))),
        Command::Animations { id } => instance::animations(world, id).map(Reply::Animations),
        Command::Pose {
            id,
            animation,
            seconds,
        } => done(pose::show(world, id, animation, seconds)),
        Command::Seek { id, seconds } => done(timeline::show(world, id, seconds)),
        Command::Key {
            id,
            entity,
            seconds,
            component,
            path,
            value,
        } => {
            let field = match (component, path) {
                (Some(component), Some(path)) => Some((component, path)),
                (None, None) => None,
                _ => {
                    return Progress::Done(Err(CommandError::BadValue(
                        "`component` and `path` go together".into(),
                    )));
                }
            };
            let keyed = Keyed {
                entity,
                field,
                seconds,
                value,
            };
            done(timeline::key(world, id, keyed, gesture))
        }
        Command::Reach { id, to } => {
            let to = Vec3::from(to) - world.resource::<Origin>().0;
            posing::reach(world, id, to, gesture).map(Reply::Reached)
        }
        Command::UsePose {
            id,
            from,
            mirrored,
            amount,
        } => done(posing::take(world, id, &from, mirrored, amount, gesture)),
        Command::SavePose { id, file } => done(posing::save(world, id, &file)),
        Command::Live { model, nodes } => done(instance::show_live(world, &model, &nodes)),
        Command::Graphs {} => Ok(Reply::Graphs(data_file::list::<Graph>(world))),
        Command::Behaviours {} => Ok(Reply::Behaviours(data_file::list::<Tree>(world))),
        Command::Cells {} => Ok(Reply::Cells(cells::list(world))),
        Command::Materials { id, file } => {
            material::list(world, id, file.as_deref()).map(Reply::Materials)
        }
        Command::SetMaterial { file, path, value } => {
            material::set(world, file, &path, value, gesture)
        }
        Command::Sounds {} => Ok(Reply::Sounds(sound::list(world))),
        Command::PlaySound { file, at, with } => {
            let origin = world.resource::<Origin>().0;
            let at = at.map(|at| Vec3::from(at) - origin);
            done(sound::play(world, file, at, &with))
        }
        Command::SetVolume { bus, volume } => done(sound::set_volume(world, bus, volume)),
        Command::RecordSound { path } => done(sound::record(world, path.as_deref())),
        Command::Effects {} => Ok(Reply::Effects(effect::list(world))),
        Command::Burst {
            file,
            at,
            direction,
        } => {
            let at = Vec3::from(at) - world.resource::<Origin>().0;
            done(effect::burst(world, &file, at, direction.into()))
        }
        Command::Preview { file } => preview::take(world, &file).map(Reply::Picture),
        Command::Emit { .. } | Command::Ask { .. } if mode == Mode::Edit => {
            Err(CommandError::WrongMode(mode))
        }
        Command::Ask { id, question } => done(mind::ask(world, id, question).map(drop)),
        Command::Questions { .. } => Ok(Reply::Questions(mind::list(world))),
        Command::MakeModel { file, text, image } => done(making::make(world, file, text, image)),
        Command::ModelsMade { .. } => Ok(Reply::ModelsMade(making::list(world))),
        Command::StopMaking { file } => done(making::stop(world, &file)),
        Command::UseAnswers { from } => done(mind::use_answers(world, from)),
        Command::Emit { id, signal, data } => done(signal::emit(world, id, &signal, |_| data)),
        Command::Query {
            with,
            without,
            fetch,
        } => query(world, &with, &without, &fetch),
        Command::Get { id } => {
            let found = edit::read(world, id).or_else(|| cells::look_up(world, id));
            let found = found.ok_or(CommandError::NoEntity(id));
            found.map(|record| Reply::Entity(edit::show(world, id, record, |_| true)))
        }
        Command::Spawn { .. }
        | Command::Despawn { .. }
        | Command::Insert { .. }
        | Command::Remove { .. }
        | Command::Set { .. }
        | Command::Animate { .. }
        | Command::Revert { .. }
        | Command::Reparent { .. }
        | Command::Batch { .. } => edit::perform(world, &command, gesture),
        Command::SplitTerrain { id, across } => terrain::split(world, id, across),
        Command::Sculpt {
            id,
            brush,
            along,
            radius,
            strength,
        } => {
            let origin = world.resource::<Origin>().0;
            let along = along.iter().map(|at| (Vec3::from(*at) - origin).to_array());
            let along: Vec<_> = along.collect();
            let along = Along::Line(&along);
            terrain::sculpt(world, id, brush, along, radius, strength, gesture)
        }
        Command::Undo {} => edit::undo(world),
        Command::Redo {} => edit::redo(world),
        Command::Play {} => go(world, Order::Play),
        Command::Pause {} => go(world, Order::Pause),
        Command::Stop {} => go(world, Order::Stop),
        Command::Step { ticks } => match step_limit(ticks).and_then(|()| go(world, Order::Step)) {
            Ok(_) => return step(world, ticks, Then::Answer),
            Err(error) => Err(error),
        },
        Command::Film { ticks, .. } => {
            match step_limit(ticks).and_then(|()| go(world, Order::Step)) {
                Ok(_) => return observe(world, command),
                Err(error) => Err(error),
            }
        }
        Command::Hold {
            keys,
            buttons,
            pointer,
            actions,
        } => done(input::hold(world, &keys, &buttons, pointer, &actions)),
        Command::Actions {} => action::list(world).map(Reply::Actions),
        Command::UseContext { name, active } => done(action::use_context(world, &name, active)),
        Command::Press { id } => done(interface::press_it(world, id)),
        Command::UseLanguage { language } => done(words::choose(world, language)),
        Command::Rebind { action, bindings } => done(action::rebind(world, &action, bindings)),
        Command::SaveGame { name, about } => done(saves::save(world, &name, about)),
        Command::LoadGame { name } => done(saves::load(world, &name)),
        Command::DeleteGame { name } => done(saves::delete(world, &name)),
        Command::SavedGames {} => Ok(Reply::SavedGames(saves::list(world))),
        Command::Record { path } => done(replay::record(world, &path)),
        Command::Replay { path, watch } => match replay::play(world, &path, watch) {
            Ok(ticks) if !watch => {
                return Progress::Later(Job::Stepping {
                    left: ticks,
                    then: Then::Compare,
                });
            }
            started => done(started.map(drop)),
        },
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
        Command::UseSteps { steps } => done(kit::take_steps(world, steps)),
        Command::UseCamera { id, ratio } => done(shots::sit(world, id, ratio)),
        Command::Join { id, to } => done(kit::join(world, id, to, gesture)),
        Command::UseBrush {
            brush,
            radius,
            strength,
        } => done(brush::take(
            world,
            Stroke {
                brush,
                radius,
                strength,
            },
        )),
        Command::Focus { .. }
        | Command::Interface {}
        | Command::Pick { .. }
        | Command::Look { .. }
        | Command::Frame { .. }
        | Command::PutDown { .. }
        | Command::Pack { .. }
        | Command::Cast { .. }
        | Command::Navmeshes {}
        | Command::Path { .. }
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
            | Command::Scripts {}
            | Command::Connections {}
            | Command::Animations { .. }
            | Command::Pose { .. }
            | Command::Seek { .. }
            | Command::SavePose { .. }
            | Command::Live { .. }
            | Command::Graphs {}
            | Command::Behaviours {}
            | Command::Cells {}
            | Command::Materials { .. }
            | Command::Sounds {}
            | Command::PlaySound { .. }
            | Command::SetVolume { .. }
            | Command::RecordSound { .. }
            | Command::Effects {}
            | Command::Burst { .. }
            | Command::Preview { .. }
            | Command::Emit { .. }
            | Command::Ask { .. }
            | Command::Questions { .. }
            | Command::MakeModel { .. }
            | Command::ModelsMade { .. }
            | Command::StopMaking { .. }
            | Command::UseAnswers { .. }
            | Command::Actions {}
            | Command::UseContext { .. }
            | Command::Interface {}
            | Command::Press { .. }
            | Command::UseLanguage { .. }
            | Command::Rebind { .. }
            | Command::Query { .. }
            | Command::Get { .. }
            | Command::Pick { .. }
            | Command::Look { .. }
            | Command::Cast { .. }
            | Command::Navmeshes {}
            | Command::Path { .. }
            | Command::Screenshot { .. }
            | Command::Hold { .. }
            | Command::SaveGame { .. }
            | Command::DeleteGame { .. }
            | Command::SavedGames {}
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

/// What dragging in the view does.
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
    let editing = game.mode() == Mode::Edit;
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
        brush: world.resource::<brush::Held>().0,
        steps: world.resource::<kit::Stepping>().0,
        through: shots::through(world),
        trusted: trust::is_given(world),
    }
}

pub fn types(world: &World) -> Vec<Type> {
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
    let fetch = (fetch.iter())
        .map(|name| Ok(kinds.find(name)?.name))
        .collect::<Result<Vec<_>, CommandError>>()?;
    let found = edit::find(world, with, without)?.into_iter().map(|id: Id| {
        let record = edit::read(world, id).expect("just found");
        edit::show(world, id, record, |name| fetch.contains(&name))
    });
    Ok(Reply::Entities(found.collect()))
}
