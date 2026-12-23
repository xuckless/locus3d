//! The editor: a Parallax app around an engine process. It reaches the engine only through commands
//! (`locus_protocol`) and the view (`locus_view`: pixels and the pointer).

mod actions;
mod console;
mod editor;
mod engine;
mod inspector;
mod known;
mod life;
mod model;
mod panel;
mod scene;
mod schema;
mod viewport;

use std::{env, path::PathBuf, process::ExitCode};

use parallax::{
    gpui::QuitMode,
    prelude::*,
    widgets::actions::{Confirm, SelectDown, SelectUp},
};

use crate::{editor::After, model::Model};

const USAGE: &str = "usage: locus-editor [--engine <path>] [<scene file>]";

/// The engine binary and the scene to open, as absolute paths: the engine may run in another directory.
fn arguments() -> Result<(PathBuf, Option<PathBuf>), String> {
    let absolute = |path| std::path::absolute(path).map_err(|error| error.to_string());
    let (mut engine, mut scene) = (None, None);
    let mut words = env::args_os().skip(1);
    while let Some(word) = words.next() {
        if word == "--engine" {
            engine = Some(absolute(words.next().ok_or(USAGE)?)?);
        } else if scene.is_none() && !word.to_string_lossy().starts_with('-') {
            scene = Some(absolute(word)?);
        } else {
            return Err(USAGE.into());
        }
    }
    let engine = match engine {
        Some(engine) => engine,
        None => (env::current_exe().map_err(|error| error.to_string())?)
            .with_file_name(format!("locus-engine{}", env::consts::EXE_SUFFIX)),
    };
    Ok((engine, scene))
}

fn main() -> ExitCode {
    let filter = env_logger::Env::default().default_filter_or("warn,locus_editor=info");
    env_logger::Builder::from_env(filter).init();
    let (engine, scene) = match arguments() {
        Ok(arguments) => arguments,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let ran = parallax::run(move |cx| {
        parallax::widgets::init(cx);
        parallax_dock_panels::init(cx);
        parallax_command_palette::init(cx);
        // The palette's text field keeps these keys for itself (PARALLAX.md).
        let context = Some("Command > TextField");
        cx.bind_keys([
            KeyBinding::new("enter", Confirm { secondary: false }, context),
            KeyBinding::new("up", SelectUp, context),
            KeyBinding::new("down", SelectDown, context),
        ]);
        actions::bind_keys(cx);
        cx.set_quit_mode(QuitMode::Explicit);
        let model = cx.new(|cx| Model::new(engine, scene, cx));
        editor::open(model.clone(), None, cx);
        // Parallax's own close button closes the window without asking (PARALLAX.md). The model is still here, so the
        // window comes back with the question.
        cx.on_window_closed(move |cx, _| match model.read(cx).known.unsaved() {
            true => editor::open(model.clone(), Some(After::Quit), cx),
            false => cx.quit(),
        })
        .detach();
    });
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
