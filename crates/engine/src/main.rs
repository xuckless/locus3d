//! The engine process. How it is seen is one choice on the command line; what it does then comes as commands on its socket.

use std::env::consts::OS;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process;

use bevy::prelude::*;
use locus_cook::{Did, Report, TARGETS};
use locus_engine::execute::Inbox;
use locus_engine::mind::worker;
use locus_engine::script::{Project, typings};
use locus_engine::server::{self, Server};
use locus_engine::view::Editor;
use locus_engine::{EnginePlugin, Screen, material, preview, scene, script, terrain, trust};
use locus_project::trust::Trusted;
use locus_protocol::{Command, engine_socket, find_engines};

const USAGE: &str = "usage: locus-engine [--headless | --view | --screenshot <file.png>] [scene.bsn]
       locus-engine --types
       locus-engine --cook [target]

  (nothing)      open a window
  --headless     no window and no display server: pictures and all else by command
  --view         show the view in the editor, whose socket is stdin; only the editor starts this
  --screenshot   save one picture of the scene and exit
  --types        write locus.d.ts into the project, and a tsconfig.json if it has none: what TypeScript editors and tsc
                 need to know about scripts; again after an engine update
  --cook         cook the models that changed, for this system or for linux, windows or android, and say what was done; for
                 android it also compiles the scripts in Rust

Commands are taken on $XDG_RUNTIME_DIR/locus3d/<process id>.sock. The project's directory, with its assets/ and scripts/,
is the one the engine is started in.";

/// The number of the engine itself among those that send commands.
const ENGINE: u64 = 0;

/// How this process runs.
enum Run {
    Window,
    Headless,
    View,
    Picture(PathBuf),
    Types,
    /// For a target by its name.
    Cook(Option<OsString>),
    /// Where the picture goes, and of what: for the engine that has the Preview command.
    Preview(PathBuf, String),
}

fn parse(args: impl Iterator<Item = OsString>) -> Option<(Run, Option<PathBuf>)> {
    let mut args = args.peekable();
    let run = match args.peek().and_then(|arg| arg.to_str()) {
        Some("--headless") => Run::Headless,
        Some("--view") => Run::View,
        Some("--types") => {
            args.next();
            return args.next().is_none().then_some((Run::Types, None));
        }
        Some("--cook") => {
            args.next();
            let target = args.next();
            return args.next().is_none().then_some((Run::Cook(target), None));
        }
        Some(preview::ARGUMENT) => {
            args.next();
            let run = Run::Preview(args.next()?.into(), args.next()?.into_string().ok()?);
            return args.next().is_none().then_some((run, None));
        }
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
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == worker::ARGUMENT)
    {
        worker::run();
    }
    let Some((run, scene)) = parse(std::env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return AppExit::from_code(2);
    };
    match run {
        Run::Types => return write_types(),
        Run::Cook(target) => return cook(target),
        _ => {}
    }
    match start(run, scene) {
        Ok(mut app) => app.run(),
        Err(error) => {
            eprintln!("the engine can't start: {error}");
            AppExit::from_code(1)
        }
    }
}

/// An engine that is only asked.
fn without_gpu() -> App {
    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        screen: Screen::NoGpu,
    });
    locus_engine::finish(&mut app);
    app
}

fn write_types() -> AppExit {
    // The actions of input.json are among the types, and take systems to read.
    let mut app = without_gpu();
    let Project(project) = app.world().resource::<Project>().clone();
    match typings::write(app.world_mut(), &project) {
        Ok(()) => AppExit::Success,
        Err(error) => {
            eprintln!("the types can't be written: {error}");
            AppExit::from_code(1)
        }
    }
}

/// One line of JSON for each model and each material, and for each scene whose terrain can't be cooked; an error if any can't.
fn cook(target: Option<OsString>) -> AppExit {
    let name = target.as_deref().unwrap_or(OS.as_ref());
    let Some(target) = TARGETS.iter().find(|target| name == target.name) else {
        let known = TARGETS.map(|target| target.name).join(", ");
        eprintln!("there is no target {}, only: {known}", name.display());
        return AppExit::from_code(2);
    };
    // No cargo there, so its scripts are compiled here.
    let compiles = target.name == "android";
    let is_trusted = || std::env::current_dir().is_ok_and(|project| Trusted::own().has(&project));
    if compiles && !is_trusted() {
        eprintln!("{}", trust::REFUSED);
        return AppExit::from_code(1);
    }
    let mut failed = 0;
    let mut tell = |report: Report| {
        failed += usize::from(matches!(report.did, Did::Failed { .. }));
        println!("{}", serde_json::to_string(&report).expect("plain data"));
    };
    let done = std::env::current_dir().and_then(|project| {
        material::cook_all(&project, target.format, &mut tell);
        locus_cook::cook_all(&project, target.format, &mut tell)?;
        // Scenes are read by the components that an engine knows.
        let engine = without_gpu();
        terrain::cook_all(engine.world(), &project, target.format, &mut tell)?;
        if compiles {
            for (file, error) in script::compile_all(&project)? {
                let error = error.text;
                tell(Report {
                    file,
                    did: Did::Failed { error },
                });
            }
        }
        Ok(())
    });
    match done {
        Ok(()) if failed == 0 => return AppExit::Success,
        Ok(()) => eprintln!("could not be cooked: {failed}"),
        Err(error) => eprintln!("the models can't be cooked: {error}"),
    }
    AppExit::from_code(1)
}

fn start(run: Run, scene: Option<PathBuf>) -> std::io::Result<App> {
    // First, as it fails when no editor started us.
    let editor = match run {
        Run::View => Some(Editor::from_stdin()?),
        _ => None,
    };
    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        screen: match run {
            Run::Window => Screen::Window,
            Run::View => Screen::Editor,
            Run::Headless | Run::Picture(_) | Run::Types | Run::Cook(_) | Run::Preview(..) => {
                Screen::Headless
            }
        },
    });
    trust::await_it(&mut app);
    if let Some(editor) = &editor {
        editor.attach(&mut app);
    }
    if let Run::Preview(path, file) = run {
        preview::draw(&mut app, path, &file);
        return Ok(app);
    }
    let inbox = app.world().resource::<Inbox>().clone();
    // Before any client's commands.
    match scene {
        Some(path) => inbox.push(
            ENGINE,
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
            ENGINE,
            Command::Screenshot {
                path,
                from: None,
                camera: None,
            },
            None,
            Box::new(|answer| {
                if let Err(error) = answer {
                    eprintln!("no picture: {error}");
                    process::exit(1);
                }
            }),
        );
        inbox.push(ENGINE, Command::Quit {}, None, Box::new(|_| {}));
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
