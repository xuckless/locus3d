//! A stand-in engine on a unix socket, and shell scripts that pass for `locus-engine`.

use std::fs;
use std::io::BufReader;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use locus_protocol::*;

/// Answers like an engine. `Quit` ends it: the connection closes and the socket goes.
pub fn stand_in(socket: PathBuf) -> Receiver<Command> {
    fs::create_dir_all(socket.parent().unwrap()).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();
    let (seen, commands) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let (seen, socket) = (seen.clone(), socket.clone());
            thread::spawn(move || {
                let mut incoming = BufReader::new(stream.try_clone().unwrap());
                let mut out = &stream;
                while let Ok(Some(Request {
                    number, command, ..
                })) = read_message(&mut incoming)
                {
                    // Status is also how the server probes: not every test cares.
                    let _ = seen.send(command.clone());
                    let result = match command {
                        Command::Quit {} => {
                            fs::remove_file(&socket).unwrap();
                            write_message(&mut out, &answer(number, Ok(Reply::Done))).unwrap();
                            stream.shutdown(std::net::Shutdown::Both).unwrap();
                            return;
                        }
                        Command::Undo {} => Err(CommandError::NoHistory),
                        Command::Spawn { .. } => Ok(Reply::Spawned(Id(7))),
                        Command::Batch { edits } => {
                            Ok(Reply::Batch(edits.iter().map(|_| Reply::Done).collect()))
                        }
                        Command::Look { .. } => Ok(Reply::Seen(vec![Seen {
                            id: Id(7),
                            name: Some("Door".into()),
                            rect: [0.0, 0.0, 10.0, 20.0],
                            distance: 2.5,
                        }])),
                        Command::Cast { .. } => Ok(Reply::Hit(None)),
                        Command::Screenshot { path, .. } => {
                            image::RgbImage::new(3136, 200).save(path).unwrap();
                            Ok(Reply::Done)
                        }
                        Command::Play {} => {
                            let log = Event::Log(Log {
                                level: Level::Error,
                                from: "door.ts".into(),
                                text: "no such door".into(),
                            });
                            write_message(&mut out, &FromEngine::News(log)).unwrap();
                            Ok(Reply::Done)
                        }
                        Command::Status {} => Ok(Reply::Status(Status {
                            mode: Mode::Edit,
                            tick: 0,
                            revision: 0,
                            scene: None,
                            unsaved: false,
                            can_undo: false,
                            can_redo: false,
                            selected: vec![],
                            tool: Tool::Select,
                            brush: Default::default(),
                            steps: Default::default(),
                            through: None,
                            trusted: true,
                        })),
                        _ => Ok(Reply::Done),
                    };
                    write_message(&mut out, &answer(number, result)).unwrap();
                }
            });
        }
    });
    commands
}

fn answer(number: u64, result: Result<Reply, CommandError>) -> FromEngine {
    FromEngine::Answer { number, result }
}

pub fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A `locus-engine` whose socket is a link to the stand-in's at `real`; it writes its process id to `pid_file`.
pub fn linked_engine(dir: &Path, real: &Path, pid_file: &Path) -> PathBuf {
    script(
        dir,
        "engine",
        &format!(
            "[ \"$*\" = --headless ] || exit 3\necho $$ > {}\nln -s {} \"$XDG_RUNTIME_DIR/locus3d/$$.sock\"\nexec sleep 1000",
            pid_file.display(),
            real.display()
        ),
    )
}
