//! The program of a finished game: plays the files in `data` beside it.
#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::{env, io, process};

use bevy::prelude::*;
use locus_engine::player::{self, Game};
use locus_protocol::engine_socket;

/// Where programs keep what is their user's, by the variables that say so, the first that is set.
const HOMES: [(&str, &str); 3] = [
    ("XDG_DATA_HOME", ""),
    ("APPDATA", ""),
    ("HOME", ".local/share"),
];

fn open() -> io::Result<App> {
    let program = env::current_exe()?;
    let files = program.with_file_name("data");
    let Game { name, .. } = Game::read(&files)?;
    let home = HOMES.iter().find_map(|(variable, below)| {
        let home = PathBuf::from(env::var_os(variable)?);
        home.is_absolute().then(|| home.join(below))
    });
    let home = home.ok_or_else(|| io::Error::other("the user has no directory"))?;
    player::open(&files, home.join(name), || engine_socket(process::id()))
}

fn main() -> AppExit {
    match open() {
        Ok(mut app) => app.run(),
        Err(error) => {
            eprintln!("the game can't start: {error}");
            AppExit::from_code(1)
        }
    }
}
