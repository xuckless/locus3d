//! The editor: a Parallax app around an engine process. It reaches the engine only through commands
//! (`locus_protocol`) and the view (`locus_view`: pixels, the pointer and the keys).

mod actions;
mod assets;
mod ball;
mod brushes;
mod console;
mod docks;
mod editor;
mod engine;
mod files;
mod film;
mod inspector;
mod kept;
mod keys;
mod known;
mod life;
mod look;
mod making;
mod model;
mod names;
mod panel;
mod playback;
mod presets;
mod project;
mod scene;
mod schema;
mod shell;
mod source;
mod staging;
mod start;
mod text;
mod typings;
mod viewport;

use std::{env, path::PathBuf, process::ExitCode};

use parallax::{gpui::QuitMode, prelude::*};

use crate::shell::{Opening, Shell};

const USAGE: &str = "usage: locus-editor [--engine <path>] [<project directory> | <scene file>]";

/// The engine binary and what to open, as absolute paths: the engine runs in the project's directory.
fn arguments() -> Result<(PathBuf, Opening), String> {
    let absolute = |path| std::path::absolute(path).map_err(|error| error.to_string());
    let (mut engine, mut open) = (None, None);
    let mut words = env::args_os().skip(1);
    while let Some(word) = words.next() {
        if word == "--engine" {
            engine = Some(absolute(words.next().ok_or(USAGE)?)?);
        } else if open.is_none() && !word.to_string_lossy().starts_with('-') {
            open = Some(absolute(word)?);
        } else {
            return Err(USAGE.into());
        }
    }
    let engine = match engine {
        Some(engine) => engine,
        None => (env::current_exe().map_err(|error| error.to_string())?)
            .with_file_name(format!("locus-engine{}", env::consts::EXE_SUFFIX)),
    };
    let opening = match open {
        None => Opening::Nothing,
        Some(project) if project.is_dir() => Opening::Project {
            project,
            scene: None,
        },
        Some(scene) if scene.is_file() => Opening::Project {
            project: project::of_scene(&scene).into(),
            scene: Some(scene),
        },
        Some(missing) => return Err(format!("{} is not there", missing.display())),
    };
    Ok((engine, opening))
}

fn main() -> ExitCode {
    let filter = env_logger::Env::default().default_filter_or("warn,locus_editor=info");
    env_logger::Builder::from_env(filter).init();
    let (engine, opening) = match arguments() {
        Ok(arguments) => arguments,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let ran = parallax::run(move |cx| {
        parallax::widgets::init(cx);
        parallax_code_editor::init(cx);
        parallax_dock_panels::init(cx);
        parallax_command_palette::init(cx);
        actions::bind_keys(cx);
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        let shell = cx.new(|_| Shell::new(engine));
        editor::open(shell, opening, cx);
    });
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
