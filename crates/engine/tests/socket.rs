//! The engine over its real socket, with several clients, good and bad.

use std::io::{BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use bevy::prelude::*;
use locus_engine::execute::Inbox;
use locus_engine::server::{Server, sweep};
use locus_engine::{EnginePlugin, Screen};
use locus_protocol::{
    Client, ClientError, Command, CommandError, Components, Event, FromEngine, Id, Level, Mode,
    Reply, Status, read_message,
};
use serde_json::{Value, json};

#[derive(Resource)]
struct Trouble(std::sync::Mutex<Receiver<()>>);

/// Waits for news that fits.
fn news(events: &Receiver<Event>, fits: impl Fn(&Event) -> bool) -> Event {
    events.iter().find(fits).expect("the engine ended first")
}

fn status(event: &Event) -> Option<&Status> {
    match event {
        Event::Changed(status) => Some(status),
        Event::Log(_) => None,
    }
}

fn send(mut stream: &UnixStream, line: &str) {
    stream.write_all(line.as_bytes()).unwrap();
}

#[test]
fn clients_share_an_engine() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("engine.sock");
    let (ready, opened) = channel();
    let (trouble, troubles) = channel();
    let socket = path.clone();
    let engine = thread::spawn(move || {
        let mut app = App::new();
        app.add_plugins(EnginePlugin {
            screen: Screen::NoGpu,
        })
        .insert_resource(Trouble(troubles.into()))
        .add_systems(Update, |trouble: Res<Trouble>| {
            if trouble.0.lock().unwrap().try_recv().is_ok() {
                error!("the bridge is {}", "out");
            }
        });
        let inbox = app.world().resource::<Inbox>().clone();
        app.insert_resource(Server::open(&socket, inbox).unwrap());
        ready.send(()).unwrap();
        app.run()
    });
    opened.recv().unwrap();

    let (one, news_one) = Client::connect(&path).unwrap();
    let (two, news_two) = Client::connect(&path).unwrap();
    let Reply::Spawned(id) = one
        .call(Command::Spawn {
            components: Components::new(),
            parent: None,
        })
        .unwrap()
    else {
        panic!("a spawn answers with the new id")
    };
    // Both hear of it, whoever did it.
    for events in [&news_one, &news_two] {
        news(events, |event| {
            status(event).is_some_and(|status| status.can_undo)
        });
    }
    assert!(matches!(
        two.call(Command::Get { id }),
        Ok(Reply::Entity(_))
    ));
    assert!(matches!(
        two.call(Command::Get { id: Id(99) }),
        Err(ClientError::Refused(CommandError::NoEntity(Id(99))))
    ));
    // Two clients with the same number are two gestures.
    let name = |name: &str| Command::Insert {
        id,
        components: Components::from([("Name".into(), json!(name))]),
    };
    one.call_in_gesture(name("a"), 7).unwrap();
    one.call_in_gesture(name("b"), 7).unwrap();
    two.call_in_gesture(name("c"), 7).unwrap();
    for expected in [Some("b"), None] {
        one.call(Command::Undo {}).unwrap();
        let Ok(Reply::Entity(entity)) = one.call(Command::Get { id }) else {
            panic!()
        };
        assert_eq!(entity.name.as_deref(), expected);
    }
    trouble.send(()).unwrap();
    let Event::Log(log) = news(
        &news_two,
        |event| matches!(event, Event::Log(log) if log.text.contains("bridge")),
    ) else {
        unreachable!()
    };
    assert_eq!(
        (log.level, log.from.as_str(), log.text.as_str()),
        (Level::Error, "socket", "the bridge is out")
    );

    // While playing, the ticks alone are no news: the next is that of the pause.
    one.call(Command::Play {}).unwrap();
    news(&news_one, |event| {
        status(event).is_some_and(|status| status.mode == Mode::Playing)
    });
    while !matches!(one.call(Command::Status {}), Ok(Reply::Status(status)) if status.tick > 5) {}
    one.call(Command::Pause {}).unwrap();
    let next = news(&news_one, |event| status(event).is_some());
    assert_eq!(status(&next).unwrap().mode, Mode::Paused);
    // Paused, a tick is news.
    one.call(Command::Step { ticks: 3 }).unwrap();
    let paused = status(&next).unwrap().tick;
    news(&news_one, |event| {
        status(event).is_some_and(|status| status.tick == paused + 3)
    });

    // A request that can't be read is answered if it has a number; else the connection ends.
    let raw = UnixStream::connect(&path).unwrap();
    let mut answers = BufReader::new(raw.try_clone().unwrap());
    send(
        &raw,
        &(json!({"number": 5, "command": {"do": "fly"}}).to_string() + "\n"),
    );
    let answer = loop {
        match read_message::<FromEngine>(&mut answers).unwrap().unwrap() {
            FromEngine::Answer { number, result } => break (number, result),
            FromEngine::News(_) => {}
        }
    };
    assert!(matches!(answer, (5, Err(CommandError::BadValue(text))) if text.contains("fly")));
    for line in ["{\"do\": \"status\"}\n", "nonsense\n"] {
        let raw = UnixStream::connect(&path).unwrap();
        send(&raw, line);
        let mut answers = BufReader::new(raw);
        while let Ok(Some(message)) = read_message::<Value>(&mut answers) {
            assert!(message.get("news").is_some(), "{message}");
        }
    }

    // One that asks and never reads is cut off, and the others never notice.
    let deaf = UnixStream::connect(&path).unwrap();
    let request = json!({"number": 1, "command": {"do": "types"}}).to_string() + "\n";
    while (&deaf).write_all(request.as_bytes()).is_ok() {}
    assert!(matches!(two.call(Command::Status {}), Ok(Reply::Status(_))));

    // The last answer arrives before the end.
    assert!(matches!(one.call(Command::Quit {}), Ok(Reply::Done)));
    assert_eq!(engine.join().unwrap(), AppExit::Success);
    assert!(!path.exists());
    assert!(matches!(
        two.call(Command::Status {}),
        Err(ClientError::Gone)
    ));
}

#[test]
fn only_the_sockets_of_dead_engines_are_swept() {
    let dir = tempfile::tempdir().unwrap();
    // No process has this number: Linux gives out at most 2^22.
    let dead = dir.path().join("4194305.sock");
    let own = dir.path().join(format!("{}.sock", std::process::id()));
    let live = dir.path().join("4194306.sock");
    for path in [&dead, &own] {
        drop(UnixListener::bind(path).unwrap());
    }
    let listener = UnixListener::bind(&live).unwrap();
    sweep(
        [&dead, &own, &live]
            .map(|path| Path::to_path_buf(path))
            .into(),
    )
    .unwrap();
    assert_eq!(
        [&dead, &own, &live].map(|path| path.exists()),
        [false, false, true]
    );
    drop(listener);
}
