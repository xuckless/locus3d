//! The command socket: any number of clients, each with a thread that reads and one that writes, so the game loop never
//! waits for any of them.

use std::io::{self, BufReader, Write};
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::{fmt, fs, process};

use bevy::log::tracing_subscriber::{Layer, layer::Context};
use bevy::log::{BoxedLayer, tracing};
use bevy::prelude::*;
use locus_protocol::socket::{UnixListener, UnixStream};
use locus_protocol::{
    CommandError, Event, FromEngine, Level, Log, Mode, Request, Status, read_message, write_message,
};
use serde_json::Value;

use crate::edit::Gesture;
use crate::execute::{Inbox, status};

/// Messages a client may leave unread before it is let go.
const BACKLOG: usize = 1024;
/// Requests of one client that may wait at once. Its next is read when one of them is answered, so a flood fills only the
/// client's own end of the socket.
const PENDING: usize = 64;
/// How long one write may take, so that a client that stopped reading can't hold up the engine's end either.
const PATIENCE: Duration = Duration::from_secs(1);

struct Client {
    stream: UnixStream,
    /// `None` ends the writing thread, after all before it.
    outbox: SyncSender<Option<Vec<u8>>>,
}

impl Client {
    /// Whether the client is still there. One that does not read is cut off.
    fn send(&self, message: Option<Vec<u8>>) -> bool {
        let sent = self.outbox.try_send(message).is_ok();
        if !sent {
            let _ = self.stream.shutdown(Shutdown::Both);
        }
        sent
    }
}

type Clients = Arc<Mutex<Vec<(Arc<Client>, JoinHandle<()>)>>>;

#[derive(Resource)]
pub struct Server {
    path: PathBuf,
    clients: Clients,
    /// What clients were last told.
    told: Option<Status>,
}

impl Server {
    /// Listens on a socket at `path`; requests go into the inbox.
    pub fn open(path: &Path, inbox: Inbox) -> io::Result<Self> {
        let listener = UnixListener::bind(path)?;
        let clients = Clients::default();
        let joined = clients.clone();
        thread::spawn(move || {
            // 0 is the engine itself.
            for (stream, number) in listener.incoming().zip(1..) {
                // Held from before its first request is read: a client that was answered misses no news from then on.
                let mut joined = joined.lock().unwrap_or_else(PoisonError::into_inner);
                // One that is gone before it is greeted is no loss.
                if let Ok(client) = stream.and_then(|stream| serve(stream, number, inbox.clone())) {
                    joined.push(client);
                }
            }
        });
        Ok(Self {
            path: path.into(),
            clients,
            told: None,
        })
    }

    fn tell(&self, event: Event) {
        let message = line(&FromEngine::News(event));
        let mut clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        clients.retain(|(client, _)| client.send(Some(message.clone())));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let clients =
            std::mem::take(&mut *self.clients.lock().unwrap_or_else(PoisonError::into_inner));
        // The last answers must be out before the process ends.
        for (client, _) in &clients {
            client.send(None);
        }
        for (client, writer) in clients {
            let _ = writer.join();
            let _ = client.stream.shutdown(Shutdown::Both);
        }
    }
}

fn line(message: &FromEngine) -> Vec<u8> {
    let mut line = Vec::new();
    write_message(&mut line, message).expect("the protocol's types are JSON");
    line
}

fn serve(
    stream: UnixStream,
    client_number: u64,
    inbox: Inbox,
) -> io::Result<(Arc<Client>, JoinHandle<()>)> {
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut incoming = BufReader::new(stream.try_clone()?);
    let mut outgoing = stream.try_clone()?;
    let (outbox, messages) = sync_channel::<Option<Vec<u8>>>(BACKLOG);
    let client = Arc::new(Client { stream, outbox });
    let writer = thread::spawn(move || {
        for message in messages.iter().map_while(|message| message) {
            if outgoing.write_all(&message).is_err() {
                let _ = outgoing.shutdown(Shutdown::Both);
                return;
            }
        }
    });
    let reader = client.clone();
    let (begin, pending) = sync_channel(PENDING);
    let pending = Arc::new(Mutex::new(pending));
    thread::spawn(move || {
        while let Ok(Some(request)) = read_message::<Value>(&mut incoming) {
            let Some(number) = request["number"].as_u64() else {
                break;
            };
            let (client, pending) = (reader.clone(), pending.clone());
            // Both ends live in this thread or in answers that are to come.
            let _ = begin.send(());
            let answer = Box::new(move |result| {
                client.send(Some(line(&FromEngine::Answer { number, result })));
                let _ = pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .try_recv();
            });
            match serde_json::from_value::<Request>(request) {
                Ok(Request {
                    command, gesture, ..
                }) => {
                    let gesture = gesture.map(|number| Gesture {
                        client: client_number,
                        number,
                    });
                    inbox.push(client_number, command, gesture, answer);
                }
                Err(error) => answer(Err(CommandError::BadValue(error.to_string()))),
            }
        }
        // The end of the connection, or a line that is no request: nothing after it can be trusted.
        let _ = reader.stream.shutdown(Shutdown::Both);
    });
    Ok((client, writer))
}

/// Removes those of the engines' sockets (`find_engines`) whose engine is no longer there.
pub fn sweep(sockets: Vec<PathBuf>) -> io::Result<()> {
    for path in sockets {
        let pid = path
            .file_stem()
            .and_then(|stem| stem.to_str()?.parse::<u32>().ok());
        // One with our own number is from before the number came round to us.
        let gone = pid.is_none_or(|pid| {
            pid == process::id() || !Path::new("/proc").join(pid.to_string()).exists()
        });
        // Its process may also only be out of our sight, in another container.
        if gone && UnixStream::connect(&path).is_err() {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

pub fn plugin(app: &mut App) {
    app.add_systems(Last, announce);
}

/// Sends the news of the frame.
fn announce(world: &mut World) {
    /// Lines of the log in one frame. A client gets no more than `BACKLOG` behind, and a script may say something in each
    /// of a thousand ticks of a Step.
    const LINES: usize = 200;
    let mut logs: Vec<Log> = match world.get_resource_mut::<Logs>() {
        Some(mut logs) => logs
            .receiver
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .try_iter()
            .collect(),
        None => Vec::new(),
    };
    if logs.len() > LINES {
        let left_out = logs.len() - LINES;
        // Those that matter most, and in the order they came.
        let mut kept: Vec<(usize, Log)> = logs.into_iter().enumerate().collect();
        kept.sort_by_key(|(_, log)| match log.level {
            Level::Error => 0,
            Level::Warn => 1,
            Level::Info => 2,
        });
        kept.truncate(LINES);
        kept.sort_by_key(|(place, _)| *place);
        logs = kept.into_iter().map(|(_, log)| log).collect();
        logs.push(Log {
            level: Level::Warn,
            from: module_path!().into(),
            text: format!("{left_out} more lines in this frame are only in the engine's own log"),
        });
    }
    let now = status(world);
    let Some(mut server) = world.get_resource_mut::<Server>() else {
        return;
    };
    for log in logs {
        server.tell(Event::Log(log));
    }
    // While playing, the tick alone is no news.
    let tick = |status: &Status| (status.mode != Mode::Playing).then_some(status.tick);
    let news = server.told.as_ref().is_none_or(|told| {
        let same_but_tick = Status {
            tick: told.tick,
            ..now.clone()
        } == *told;
        !same_but_tick || tick(&now) != tick(told)
    });
    if news {
        server.tell(Event::Changed(now.clone()));
        server.told = Some(now);
    }
}

/// The engine's warnings and errors, and all that scripts say, on their way to the clients.
#[derive(Resource)]
struct Logs {
    sender: mpsc::Sender<Log>,
    receiver: Mutex<Receiver<Log>>,
}

/// Marks what is on its way to the clients already.
const TOLD: &str = "script";

/// Something a script says: for the clients, and for the engine's own log.
pub fn say(world: &World, level: Level, from: &str, text: String) {
    match level {
        Level::Info => info!(target: TOLD, "{from}: {text}"),
        Level::Warn => warn!(target: TOLD, "{from}: {text}"),
        Level::Error => error!(target: TOLD, "{from}: {text}"),
    }
    if let Some(logs) = world.get_resource::<Logs>() {
        let from = from.into();
        // Both ends are in the same resource.
        let _ = logs.sender.send(Log { level, from, text });
    }
}

struct ToClients(mpsc::Sender<Log>);

/// For Bevy's log plugin: copies warnings and errors for the clients.
pub fn log_layer(app: &mut App) -> Option<BoxedLayer> {
    let (sender, receiver) = mpsc::channel();
    app.insert_resource(Logs {
        sender: sender.clone(),
        receiver: Mutex::new(receiver),
    });
    Some(Box::new(ToClients(sender)))
}

impl<S: tracing::Subscriber> Layer<S> for ToClients {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        if event.metadata().target() == TOLD {
            return;
        }
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => Level::Error,
            tracing::Level::WARN => Level::Warn,
            _ => return,
        };
        let mut text = Text::default();
        event.record(&mut text);
        // Fails only when the engine is ending.
        let _ = self.0.send(Log {
            level,
            from: text
                .from
                .unwrap_or_else(|| event.metadata().target().into()),
            text: text.message,
        });
    }
}

#[derive(Default)]
struct Text {
    message: String,
    /// Set on messages that come through the `log` crate, whose own target says nothing.
    from: Option<String>,
}

impl tracing::field::Visit for Text {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        match field.name() {
            "message" => self.message = format!("{value:?}"),
            "log.target" => self.from = Some(format!("{value:?}").trim_matches('"').into()),
            _ => {}
        }
    }
}
