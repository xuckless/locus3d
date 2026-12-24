//! How messages travel: one JSON value a line over a unix socket in the user's private runtime directory. Not HTTP or
//! TCP, which any web page or user on the machine could reach.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::{env, fs};

use serde::{Serialize, de::DeserializeOwned};

/// Names the directory where engines put their sockets, which only the user can enter.
const RUNTIME: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_RUNTIME_DIR"
};

fn socket_dir() -> io::Result<PathBuf> {
    let runtime = env::var_os(RUNTIME)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{RUNTIME} is not set")))?;
    Ok(PathBuf::from(runtime).join("locus3d"))
}

/// The socket path of the engine with this process id; its directory exists afterwards.
pub fn engine_socket(pid: u32) -> io::Result<PathBuf> {
    let dir = socket_dir()?;
    fs::create_dir_all(&dir)?;
    Ok(dir.join(format!("{pid}.sock")))
}

/// Sockets of engines, newest first. One may be left over from a crash: connecting tells.
pub fn find_engines() -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(socket_dir()?) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.path().extension().is_some_and(|e| e == "sock") {
            found.push((entry.metadata()?.modified()?, entry.path()));
        }
    }
    found.sort();
    Ok(found.into_iter().rev().map(|(_, path)| path).collect())
}

pub fn write_message(to: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    to.write_all(&line)
}

/// The next message, or `None` at the end of the stream.
pub fn read_message<T: DeserializeOwned>(from: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = Vec::new();
    match from.read_until(b'\n', &mut line)? {
        0 => Ok(None),
        _ => Ok(Some(serde_json::from_slice(&line)?)),
    }
}
