//! A finished game: `pack` has made its files out of a project, and here they are played. Nothing of the editor is needed,
//! and nobody can send it commands, unless it was packed to be tried out.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use std::{env, fs, io};

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};
use locus_protocol::Command;
use serde::{Deserialize, Serialize};

use crate::execute::Inbox;
use crate::scene::SceneFile;
use crate::script::{self, Own};
use crate::server::Server;
use crate::{EnginePlugin, Screen, material};

/// Says what the game is, beside its other files. A project has none.
pub const FILE: &str = "packed.json";

#[derive(Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    /// The one it begins with.
    pub scene: String,
    /// Takes commands as an engine does, to be tried out.
    pub commands: bool,
}

impl Game {
    pub fn read(files: &Path) -> io::Result<Self> {
        Ok(serde_json::from_slice(&fs::read(files.join(FILE))?)?)
    }
}

/// Whether these are the files of a finished game, of which nothing is to be cooked.
pub fn is_packed(files: &Path) -> bool {
    files.join(FILE).exists()
}

/// The number of the engine itself among those that send commands.
const ENGINE: u64 = 0;
/// So many frames in a row have nothing left to prepare before the game begins.
const CALM: u32 = 3;
/// It begins then in any case: a driver may be slow, and a picture that is not whole is better than none.
const PATIENCE: Duration = Duration::from_secs(30);

/// Black, until the scene can be shown whole: its files are loaded, and the GPU's programs for it are compiled.
#[derive(Resource)]
struct Curtain {
    cloth: Entity,
    since: Instant,
    calm: u32,
    /// How many programs are being compiled.
    compiling: Arc<AtomicUsize>,
}

/// The game with these files. `own` is the player's directory, for saved games and inputs, and `socket` gives where it takes
/// commands, if it does.
pub fn open(
    files: &Path,
    own: PathBuf,
    socket: impl FnOnce() -> io::Result<PathBuf>,
) -> io::Result<App> {
    let game = Game::read(files)?;
    fs::create_dir_all(&own)?;
    // Everywhere the engine is started in the project's directory.
    env::set_current_dir(files)?;
    let mut app = App::new();
    app.insert_resource(Own(own)).add_plugins(EnginePlugin {
        screen: Screen::Window,
    });
    let world = app.world_mut();
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.title.clone_from(&game.name);
    }
    let inbox = world.resource::<Inbox>().clone();
    let path = game.scene.into();
    order(&inbox, Command::Open { path });
    if game.commands {
        app.insert_resource(Server::open(&socket()?, inbox)?);
    }

    let compiling = Arc::new(AtomicUsize::new(usize::MAX));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        let compiling = compiling.clone();
        let count = move |cache: Res<PipelineCache>| {
            compiling.store(cache.waiting_pipelines().count(), Ordering::Relaxed);
        };
        render.add_systems(Render, count.in_set(RenderSystems::Cleanup));
    }
    let cloth = (
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(i32::MAX),
    );
    let cloth = app.world_mut().spawn(cloth).id();
    app.insert_resource(Curtain {
        cloth,
        since: Instant::now(),
        calm: 0,
        compiling,
    });
    app.add_systems(Update, raise.run_if(resource_exists::<Curtain>));
    Ok(app)
}

fn order(inbox: &Inbox, command: Command) {
    let answer = Box::new(|answer| {
        if let Err(error) = answer {
            error!("the game can't begin: {error}");
        }
    });
    inbox.push(ENGINE, command, None, answer);
}

/// Has the game begin when all is there.
fn raise(world: &mut World) {
    let is_open = world.resource::<SceneFile>().0.is_some();
    let is_whole = is_open && script::ready(world) && material::settle(world);
    let mut curtain = world.resource_mut::<Curtain>();
    let is_calm = is_whole && curtain.compiling.load(Ordering::Relaxed) == 0;
    curtain.calm = if is_calm { curtain.calm + 1 } else { 0 };
    if curtain.calm < CALM && curtain.since.elapsed() < PATIENCE {
        return;
    }
    let cloth = curtain.cloth;
    world.remove_resource::<Curtain>();
    world.despawn(cloth);
    order(world.resource(), Command::Play {});
}
