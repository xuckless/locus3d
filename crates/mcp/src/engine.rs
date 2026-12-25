//! The engines this server knows: the one in use, the ones it started, and what they said.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{env, io, mem, process, thread};

use locus_project::trust::REFUSED;
use locus_protocol::{
    Client, ClientError, Command, Event, Reply, Status, engine_socket, find_engines,
};
use serde_json::{Value, json};

use crate::command::absolute;

/// Events kept for `engine_log`.
const LOG_LINES: usize = 500;
/// How long a listed engine has to answer before it counts as not answering.
const PROBE: Duration = Duration::from_secs(2);
/// How long a started engine has to answer: the first run may compile shaders.
const START: Duration = Duration::from_secs(120);
const HOW_TO: &str =
    "Start one with engine_start or `locus start`; choose one with engine_connect or `--engine`.";
/// How long a command may take, past which the engine counts as hung: a first screenshot may compile shaders.
const ANSWER: Duration = Duration::from_secs(120);
/// Added per tick of a `step`, which rightly takes long: six times slower than real time still passes.
const PER_TICK: Duration = Duration::from_millis(100);

fn limit(command: &Command) -> Duration {
    match command {
        Command::Step { ticks } => ANSWER + PER_TICK * *ticks,
        // Each picture is a frame or two.
        Command::Film { ticks, views, .. } => {
            ANSWER + PER_TICK * ticks.saturating_mul(1 + views.len() as u32)
        }
        // It says only in its file how long it is: up to an hour of the game.
        Command::Replay { watch: false, .. } => ANSWER + PER_TICK * 216_000,
        _ => ANSWER,
    }
}

/// How long an engine we start lives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Life {
    /// Ends when we do.
    WithUs,
    /// Stays until told to `quit`.
    Stays,
}

#[derive(Clone)]
struct Connection {
    socket: PathBuf,
    client: Arc<Client>,
}

/// An engine that is our child: it ends with us, and its files go with it.
struct Started {
    child: Child,
    socket: Option<PathBuf>,
    stderr: PathBuf,
}

impl Drop for Started {
    fn drop(&mut self) {
        // Both fail only when the process is already gone.
        let _ = self.child.kill();
        let _ = self.child.wait();
        // A file that is not there needs no removing.
        for file in self.socket.iter().chain([&self.stderr]) {
            let _ = fs::remove_file(file);
        }
    }
}

#[derive(Default)]
pub struct Engines {
    current: Mutex<Option<Connection>>,
    started: Mutex<Vec<Started>>,
    events: Arc<Mutex<VecDeque<Event>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A new file name in the engines' directory, which only the user can enter.
pub fn private_file(kind: &str, extension: &str) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let socket = engine_socket(process::id()).map_err(|error| error.to_string())?;
    Ok(socket.with_file_name(format!("{kind}-{}-{number}.{extension}", process::id())))
}

/// The status of the engine at a socket, if it answers in time.
fn probe(socket: &Path) -> Option<Status> {
    let (client, _) = Client::connect(socket).ok()?;
    match client.call_within(Command::Status {}, PROBE) {
        Ok(Reply::Status(status)) => Some(status),
        _ => None,
    }
}

/// Where the engine at a socket was started, which is its project. Its socket has its number for a name.
fn directory(socket: &Path) -> Option<PathBuf> {
    fs::read_link(Path::new("/proc").join(socket.file_stem()?).join("cwd")).ok()
}

/// The `locus-engine` program: the one beside ours, unless `LOCUS_ENGINE` names another.
pub fn program() -> Result<PathBuf, String> {
    match env::var_os("LOCUS_ENGINE") {
        Some(program) => Ok(program.into()),
        None => Ok(env::current_exe()
            .map_err(|error| error.to_string())?
            .with_file_name("locus-engine")),
    }
}

impl Engines {
    fn use_socket(&self, socket: &Path) -> io::Result<Connection> {
        let (client, events) = Client::connect(socket)?;
        let kept = self.events.clone();
        thread::spawn(move || {
            for event in events {
                let mut kept = lock(&kept);
                // Status changes come every frame while editing: only the last of a run is worth keeping.
                if matches!(event, Event::Changed(_))
                    && matches!(kept.back(), Some(Event::Changed(_)))
                {
                    kept.pop_back();
                } else if kept.len() == LOG_LINES {
                    kept.pop_front();
                }
                kept.push_back(event);
            }
        });
        let connection = Connection {
            socket: socket.to_owned(),
            client: Arc::new(client),
        };
        *lock(&self.current) = Some(connection.clone());
        Ok(connection)
    }

    /// The engine in use; with none chosen, the only one running, or of several the only one in our directory.
    fn connection(&self) -> Result<Connection, String> {
        if let Some(connection) = lock(&self.current).clone() {
            return Ok(connection);
        }
        let mut running = find_engines().map_err(|error| error.to_string())?;
        running.retain(|socket| UnixStream::connect(socket).is_ok());
        let here = env::current_dir().ok();
        let is_here = |socket: &&PathBuf| here.is_some() && directory(socket) == here;
        let near: Vec<PathBuf> = running.iter().filter(is_here).cloned().collect();
        if near.len() == 1 {
            running = near;
        }
        match running.as_slice() {
            [] => Err(format!("no engine is running. {HOW_TO}")),
            [only] => self.use_socket(only).map_err(|error| error.to_string()),
            several => Err(format!(
                "several engines are running: choose one with engine_connect: {several:?}"
            )),
        }
    }

    pub fn send(&self, command: Command) -> Result<Reply, String> {
        let command = absolute(command)?;
        let Connection { socket, client } = self.connection()?;
        let limit = limit(&command);
        client
            .call_within(command, limit)
            .map_err(|error| match error {
                ClientError::Refused(refused) => refused.to_string(),
                slow @ ClientError::Slow(_) => slow.to_string(),
                ClientError::Gone => {
                    let mut current = lock(&self.current);
                    // Another call may have chosen a new engine meanwhile.
                    if current
                        .as_ref()
                        .is_some_and(|now| Arc::ptr_eq(&now.client, &client))
                    {
                        *current = None;
                    }
                    format!(
                        "the engine at {} is gone: it crashed, or was ended as it took more memory than LOCUS_ENGINE_GB, 8 if not set. {HOW_TO}",
                        socket.display()
                    )
                }
            })
    }

    pub fn connect(&self, socket: &Path) -> Result<Value, String> {
        self.use_socket(socket)
            .map_err(|error| format!("no engine answers at {}: {error}", socket.display()))?;
        Ok(json!({"socket": socket}))
    }

    pub fn list(&self) -> Result<Value, String> {
        let current = lock(&self.current).as_ref().map(|c| c.socket.clone());
        let engines: Vec<Value> = find_engines()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|socket| {
                let status = probe(&socket);
                json!({
                    "in_use": current.as_ref() == Some(&socket),
                    "socket": socket,
                    "answers": status.is_some(),
                    "status": status,
                })
            })
            .collect();
        Ok(json!({"engines": engines}))
    }

    pub fn start(&self, scene: Option<&Path>, life: Life) -> Result<Value, String> {
        let program = program()?;
        let stderr = private_file("engine", "log")?;
        let log = File::create(&stderr).map_err(|error| error.to_string())?;
        // Its stdout must not reach ours, which carries MCP.
        let mut spawn = process::Command::new(&program);
        spawn
            .arg("--headless")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log);
        // One that stays must not get the signals of the terminal that started it.
        if life == Life::Stays {
            spawn.process_group(0);
        }
        let child = spawn.spawn().map_err(|error| {
            format!(
                "can't start {}: {error}. Set LOCUS_ENGINE to the locus-engine binary.",
                program.display()
            )
        })?;
        let socket = engine_socket(child.id()).map_err(|error| error.to_string())?;
        let mut engine = Started {
            child,
            socket: None,
            stderr: stderr.clone(),
        };
        let since = Instant::now();
        let status = loop {
            if let Some(status) = probe(&socket) {
                break status;
            }
            let exit = engine.child.try_wait().map_err(|error| error.to_string())?;
            let why = match exit {
                Some(status) => format!("ended with {status}"),
                None if since.elapsed() > START => "does not answer".into(),
                None => {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
            };
            let said = fs::read_to_string(&stderr).unwrap_or_default();
            let mut last: Vec<&str> = said.lines().rev().take(20).collect();
            last.reverse();
            return Err(format!(
                "{} {why}. It said:\n{}",
                program.display(),
                last.join("\n")
            ));
        };
        engine.socket = Some(socket.clone());
        self.use_socket(&socket)
            .map_err(|error| error.to_string())?;
        if let Some(scene) = scene {
            let path = scene.to_owned();
            self.send(Command::Open { path }).map_err(|error| {
                format!("the engine started, but the scene did not open: {error}")
            })?;
        }
        match life {
            Life::WithUs => lock(&self.started).push(engine),
            // Never dropped: dropping is what ends it.
            Life::Stays => mem::forget(engine),
        }
        let mut started = json!({"socket": socket, "stderr": stderr});
        if !status.trusted {
            started["note"] = json!(REFUSED);
        }
        Ok(started)
    }

    pub fn log(&self) -> Value {
        json!({"events": *lock(&self.events).make_contiguous()})
    }

    /// Ends the engines we started.
    pub fn shutdown(&self) {
        lock(&self.started).clear();
    }
}
