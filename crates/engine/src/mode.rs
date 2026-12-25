//! Edit, Playing, Paused: the table of transitions, and the clock that runs the simulation.
//!
//! Everything that simulates runs in `FixedMain`, `TICK_HZ` times a second while Playing, for exactly the ticks of a
//! Step while Paused, and never in Edit. What the commands do in each mode:
//!
//! | Command | Edit | Playing | Paused |
//! |---|---|---|---|
//! | Play | starts the game | nothing | goes on |
//! | Pause | starts the game, held before its first tick | holds it | nothing |
//! | Step, Film | refused | refused | runs the ticks |
//! | Stop | nothing | ends the game, scene back | ends the game, scene back |
//! | Undo, Redo, NewScene, Open, Pose, Seek, Key, Sculpt, SetMaterial | yes | refused | refused |
//! | edits | history | not history, gone at Stop | not history, gone at Stop |
//! | Save | yes | writes the scene that Stop brings back | the same |
//! | Live | yes | all but what the game moves | the same |
//! | Hold | from the first tick of the game | from the next tick | from the next tick |
//! | Scripts | builds and starts them, to check | what runs, and what went wrong | the same |
//! | Connections | checks them | the same | the same |
//! | Burst, PlaySound | refused | plays it | the same |
//! | SetVolume | refused | until the game ends | the same |
//! | Emit | refused | called at the end of the next tick | the same |
//! | UseContext | refused | until the game ends | the same |
//! | Press | refused | yes | yes |
//! | SaveGame | refused | yes | yes |
//! | LoadGame | starts the game, held where that was | goes on from there | held there |
//! | Record, Replay | start the game, held | refused | refused |
//! | the rest | yes | yes | yes |
//!
//! No tick runs before the scripts in use are built (`script`): Playing stands still until then, and a Step waits while
//! the commands of other clients are answered.

use std::time::Duration;

use avian3d::prelude::{Physics, Substeps};
use bevy::app::{FixedMain, FixedMainScheduleOrder};
use bevy::ecs::message::signal_message_update_system;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy_transform_interpolation::{
    RotationEasingState, TransformEasingSystems, TranslationEasingState,
};
use locus_protocol::{Command, CommandError, Mode};

use crate::bones::{self, Bones};
use crate::cells::{self, Store};
use crate::edit::{self, Records};
use crate::ids::Ids;
use crate::{
    TICK_HZ, action, behaviour, cloth, effect, input, interface, mind, nav, replay, saves, script,
    sound,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Play,
    Pause,
    Step,
    Stop,
}

/// Every transition is a row here; `None` refuses.
fn next(mode: Mode, order: Order) -> Option<Mode> {
    use {Mode::*, Order::*};
    match (mode, order) {
        (Edit, Play) => Some(Playing),
        // A playtest that is to repeat must not depend on how soon after Play its Pause arrives.
        (Edit, Pause) => Some(Paused),
        (Edit, Step) => None,
        (Edit, Stop) => Some(Edit),
        (Playing, Play) => Some(Playing),
        (Playing, Pause) => Some(Paused),
        (Playing, Step) => None,
        (Playing, Stop) => Some(Edit),
        (Paused, Play) => Some(Playing),
        (Paused, Pause) => Some(Paused),
        (Paused, Step) => Some(Paused),
        (Paused, Stop) => Some(Edit),
    }
}

/// Which commands only make sense while editing: history and files belong to the scene, not to a running game.
pub fn edit_only(command: &Command) -> bool {
    matches!(
        command,
        Command::Undo {}
            | Command::Redo {}
            | Command::NewScene {}
            | Command::Open { .. }
            | Command::Pose { .. }
            | Command::Seek { .. }
            | Command::Key { .. }
            | Command::Reach { .. }
            | Command::UsePose { .. }
            | Command::SavePose { .. }
            | Command::UseCamera { .. }
            | Command::Frame { .. }
            | Command::Join { .. }
            | Command::PutDown { .. }
            | Command::Pack { .. }
            | Command::Sculpt { .. }
            | Command::SplitTerrain { .. }
            | Command::SetMaterial { .. }
            | Command::Record { .. }
            | Command::Replay { .. }
            | Command::UseAnswers { .. }
            | Command::MakeModel { .. }
    )
}

/// A game that has been started and not stopped.
pub struct Run {
    tick: u64,
    /// The scene that Stop brings back, and its cells.
    before: Records,
    cells: Store,
    /// The next new id then. Those of a game are its own, so that they are the same each time it is played, and are never
    /// one that a later version of the scene has.
    next: u64,
}

/// The first id of what games make.
const FIRST_OF_GAME: u64 = 1_000_000_000;

#[derive(Resource, Default)]
pub enum Game {
    #[default]
    Edit,
    Playing(Run),
    Paused(Run),
}

impl Game {
    pub fn mode(&self) -> Mode {
        match self {
            Self::Edit => Mode::Edit,
            Self::Playing(_) => Mode::Playing,
            Self::Paused(_) => Mode::Paused,
        }
    }

    fn run(&self) -> Option<&Run> {
        match self {
            Self::Edit => None,
            Self::Playing(run) | Self::Paused(run) => Some(run),
        }
    }

    pub fn tick(&self) -> u64 {
        self.run().map_or(0, |run| run.tick)
    }

    /// The scene as it was before Play, if the game runs.
    pub fn before(&self) -> Option<(&Records, &Store)> {
        self.run().map(|run| (&run.before, &run.cells))
    }

    /// The cells of that are in files now.
    pub fn mark_saved(&mut self, cells: Store) {
        if let Self::Playing(run) | Self::Paused(run) = self {
            run.cells = cells;
        }
    }
}

/// Runs first in every tick: counts it and gives it its input.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct TickStart;

/// Then all that moves the game on.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Tick;

/// While a menu has the game stand still, only what the menu says is done.
fn go_on(world: &mut World) {
    if interface::stops(world) {
        script::deliver(world);
        finish_easing(world);
        let _ = world.run_system_cached(signal_message_update_system);
        return;
    }
    world.run_schedule(FixedFirst);
    world.run_schedule(FixedPreUpdate);
    world.run_schedule(FixedUpdate);
    world.run_schedule(FixedPostUpdate);
    world.run_schedule(FixedLast);
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Game>()
        .insert_resource(Time::<Fixed>::from_hz(TICK_HZ))
        .init_schedule(TickStart)
        .add_systems(
            TickStart,
            (
                interface::begin,
                cells::tick,
                bones::fold,
                count.run_if(not(interface::stops)),
                saves::give_back,
                mind::hear,
                input::deliver,
                interface::act,
                action::feed,
            )
                .chain(),
        )
        // A command that stops the clock does so when this frame's time has already been measured.
        .configure_sets(
            RunFixedMainLoop,
            RunFixedMainLoopSystems::FixedMainLoop.run_if(ticking),
        )
        // With no tick drawn between, there is nothing to ease; and a held world shows exactly its last tick.
        .configure_sets(
            RunFixedMainLoop,
            TransformEasingSystems::Ease.run_if(ticking),
        )
        // Bevy drops old messages only after a tick, so without ticks they would pile up.
        .add_systems(First, signal_message_update_system.run_if(not(ticking)));
    app.add_systems(Tick, go_on);
    (app.world_mut().resource_mut::<FixedMainScheduleOrder>()).labels =
        vec![TickStart.intern(), Tick.intern()];
    // Where ticks take longer than the time they stand for, more of them in a frame would only make the next one later
    // still. Below 20 frames a second the game slows down.
    let mut clock = app.world_mut().resource_mut::<Time<Virtual>>();
    clock.set_max_delta(Duration::from_millis(50));
    clock.pause();
}

/// Whether ticks run with the time.
pub fn ticking(world: &World) -> bool {
    ticks(world.resource(), world.resource())
}

pub fn ticks(game: &Game, waiting: &script::Waiting) -> bool {
    game.mode() == Mode::Playing && !waiting.0
}

fn count(mut game: ResMut<Game>) {
    if let Game::Playing(run) | Game::Paused(run) = &mut *game {
        run.tick += 1;
    }
}

/// Moves the engine to the mode the order leads to, or refuses. For Step this only asks; `tick` runs the ticks.
pub fn transition(world: &mut World, order: Order) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    let next = next(mode, order).ok_or(CommandError::WrongMode(mode))?;
    if next == mode {
        return Ok(());
    }
    if next == Mode::Edit {
        replay::end(world);
    }
    let run = match std::mem::take(&mut *world.resource_mut::<Game>()) {
        Game::Playing(run) | Game::Paused(run) => run,
        Game::Edit => begin(world),
    };
    let game = match next {
        Mode::Playing => Game::Playing(run),
        Mode::Paused => {
            finish_easing(world);
            Game::Paused(run)
        }
        Mode::Edit => {
            input::let_go(world);
            action::reset(world);
            interface::reset(world);
            mind::end(world);
            cells::show(world, &run.before, run.cells);
            saves::forget(world);
            world.resource_mut::<Ids>().next = run.next;
            Game::Edit
        }
    };
    let mut clock = world.resource_mut::<Time<Virtual>>();
    match next {
        Mode::Playing => clock.unpause(),
        Mode::Edit | Mode::Paused => clock.pause(),
    }
    world.insert_resource(game);
    match (mode, next) {
        (Mode::Edit, _) => {
            script::begin(world);
            effect::rehearse(world);
        }
        (_, Mode::Edit) => {
            script::end(world);
            effect::end(world);
            cloth::end(world);
            sound::end(world);
        }
        _ => {}
    }
    Ok(())
}

/// Every run starts from the same state: entities made anew from the scene, clocks at zero, nothing pressed.
fn begin(world: &mut World) -> Run {
    let before = edit::read_all(world);
    let cells = cells::store(world);
    input::forget(world);
    // The cells around the game's own camera, not around who edits.
    world.insert_resource(Game::Paused(Run {
        tick: 0,
        before: default(),
        cells: default(),
        next: 0,
    }));
    go_on_from(world, &before, cells.clone(), 0);
    let mut ids = world.resource_mut::<Ids>();
    let next = ids.next;
    ids.next = next.max(FIRST_OF_GAME);
    mind::begin(world);
    Run {
        tick: 0,
        before,
        cells,
        next,
    }
}

/// Puts another state of the scene in place of the one that is there, and has the game go on with it.
pub fn go_on_from(world: &mut World, records: &Records, cells: Store, tick: u64) {
    world.insert_resource(Time::<Fixed>::from_hz(TICK_HZ));
    world.insert_resource(Time::<Physics>::default());
    world.insert_resource(Time::new_with(Substeps));
    action::reset(world);
    interface::reset(world);
    if let Game::Playing(run) | Game::Paused(run) = &mut *world.resource_mut::<Game>() {
        run.tick = tick;
    }
    cells::show(world, records, cells);
    nav::begin(world);
    behaviour::begin(world);
}

/// Runs one tick now, whatever the time. The world is left showing its end.
pub fn tick(world: &mut World) {
    let mut fixed = world.resource_mut::<Time<Fixed>>();
    let timestep = fixed.timestep();
    fixed.advance_by(timestep);
    let time = fixed.as_generic();
    world.insert_resource(time);
    input::swap(world);
    world.run_schedule(FixedMain);
    input::swap(world);
    let time = world.resource::<Time<Virtual>>().as_generic();
    world.insert_resource(time);
}

/// Puts moving entities where the last tick left them, not between two ticks.
pub fn finish_easing(world: &mut World) {
    let mut moving = world.query::<(
        &mut Transform,
        &mut TranslationEasingState,
        &mut RotationEasingState,
    )>();
    for (mut transform, mut translation, mut rotation) in moving.iter_mut(world) {
        transform.translation = translation.end.unwrap_or(transform.translation);
        transform.rotation = rotation.end.unwrap_or(transform.rotation);
        *translation = default();
        *rotation = default();
    }
    for mut bones in world.query::<&mut Bones>().iter_mut(world) {
        bones.rest();
    }
}

#[cfg(test)]
mod tests {
    use super::{Order::*, *};
    use Mode::*;

    #[test]
    fn every_mode_and_event() {
        let rows = [
            (Edit, Play, Some(Playing)),
            (Edit, Pause, Some(Paused)),
            (Edit, Step, None),
            (Edit, Stop, Some(Edit)),
            (Playing, Play, Some(Playing)),
            (Playing, Pause, Some(Paused)),
            (Playing, Step, None),
            (Playing, Stop, Some(Edit)),
            (Paused, Play, Some(Playing)),
            (Paused, Pause, Some(Paused)),
            (Paused, Step, Some(Paused)),
            (Paused, Stop, Some(Edit)),
        ];
        for (mode, order, expected) in rows {
            assert_eq!(next(mode, order), expected, "{mode:?} on {order:?}");
        }
    }
}
