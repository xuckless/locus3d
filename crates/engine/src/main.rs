//! The engine process. How it is seen is one choice on the command line; what it does then comes as commands on its socket.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process;

use bevy::prelude::*;
use locus_engine::execute::Inbox;
use locus_engine::server::{self, Server};
use locus_engine::view::Editor;
use locus_engine::{EnginePlugin, Screen, scene};
use locus_protocol::{Command, engine_socket, find_engines};

const USAGE: &str = "usage: locus-engine [--headless | --view | --screenshot <file.png>] [scene.bsn]

  (nothing)      open a window
  --headless     no window and no display server: pictures and all else by command
  --view         show the view in the editor, whose socket is stdin; only the editor starts this
  --screenshot   save one picture of the scene and exit

Commands are taken on $XDG_RUNTIME_DIR/locus3d/<process id>.sock. The project's directory, with its assets/, is the one
the engine is started in.";

/// How this process runs.
enum Run {
    Window,
    Headless,
    View,
    Picture(PathBuf),
}

fn parse(args: impl Iterator<Item = OsString>) -> Option<(Run, Option<PathBuf>)> {
    let mut args = args.peekable();
    let run = match args.peek().and_then(|arg| arg.to_str()) {
        Some("--headless") => Run::Headless,
        Some("--view") => Run::View,
        Some("--screenshot") => {
            args.next();
            Run::Picture(args.peek()?.into())
        }
        Some(other) if other.starts_with('-') => return None,
        _ => return scene_only(Run::Window, args),
    };
    args.next();
    scene_only(run, args)
}

fn scene_only(
    run: Run,
    mut args: impl Iterator<Item = OsString>,
) -> Option<(Run, Option<PathBuf>)> {
    let scene = args.next().map(PathBuf::from);
    let known = scene
        .as_ref()
        .is_none_or(|scene| !scene.to_string_lossy().starts_with('-'));
    (known && args.next().is_none()).then_some((run, scene))
}

fn main() -> AppExit {
    let Some((run, scene)) = parse(std::env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return AppExit::from_code(2);
    };
    match start(run, scene) {
        Ok(mut app) => app.run(),
        Err(error) => {
            eprintln!("the engine can't start: {error}");
            AppExit::from_code(1)
        }
    }
}

fn start(run: Run, scene: Option<PathBuf>) -> std::io::Result<App> {
    // First, as it fails when no editor started us.
    let editor = match run {
        Run::View => Some(Editor::from_stdin()?),
        Run::Window | Run::Headless | Run::Picture(_) => None,
    };
    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        screen: match run {
            Run::Window => Screen::Window,
            Run::View => Screen::Editor,
            Run::Headless | Run::Picture(_) => Screen::Headless,
        },
    });
    if let Some(editor) = &editor {
        editor.attach(&mut app);
    }
    let inbox = app.world().resource::<Inbox>().clone();
    // Before any client's commands.
    match scene {
        Some(path) => inbox.push(
            Command::Open { path },
            None,
            Box::new(|answer| {
                if let Err(error) = answer {
                    error!("the scene was not opened: {error}");
                }
            }),
        ),
        None => {
            // The Eye, which goes where the scene's camera is, comes at Startup.
            app.add_systems(PostStartup, scene::demo);
        }
    }
    if let Run::Picture(path) = run {
        inbox.push(
            Command::Screenshot { path, from: None },
            None,
            Box::new(|answer| {
                if let Err(error) = answer {
                    eprintln!("no picture: {error}");
                    process::exit(1);
                }
            }),
        );
        inbox.push(Command::Quit {}, None, Box::new(|_| {}));
        return Ok(app);
    }
    if let Err(error) = find_engines().and_then(server::sweep) {
        warn!("old sockets stay: {error}");
    }
    let server = Server::open(&engine_socket(process::id())?, inbox)?;
    app.insert_resource(server);
    if let Some(editor) = editor {
        editor.ready()?;
    }
    Ok(app)
}
