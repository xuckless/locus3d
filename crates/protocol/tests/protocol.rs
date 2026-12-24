//! The wire format, the tool schema and the client, against a stand-in engine.

use std::io::BufReader;
use std::os::unix::net::UnixListener;
use std::thread;

use locus_protocol::*;
use schemars::schema_for;
use serde_json::{Value, json};

/// The JSON a hand-written client may send, and what it means.
#[test]
fn commands_read_from_json() {
    let rows = [
        (json!({"do": "status"}), Some(Command::Status {})),
        (
            json!({"do": "query"}),
            Some(Command::Query {
                with: vec![],
                without: vec![],
                fetch: vec![],
            }),
        ),
        (
            json!({"do": "spawn"}),
            Some(Command::Spawn {
                components: Components::new(),
                parent: None,
            }),
        ),
        (
            json!({"do": "set", "id": 3, "component": "Transform", "path": "translation.x", "value": 1.5}),
            Some(Command::Set {
                id: Id(3),
                component: "Transform".into(),
                path: "translation.x".into(),
                value: json!(1.5),
            }),
        ),
        (json!({"do": "save"}), Some(Command::Save { path: None })),
        (
            json!({"do": "step", "ticks": 2}),
            Some(Command::Step { ticks: 2 }),
        ),
        (
            json!({"do": "hold", "keys": ["KeyW"], "buttons": ["left"]}),
            Some(Command::Hold {
                keys: vec!["KeyW".into()],
                buttons: vec![PointerButton::Left],
                pointer: [0.0, 0.0],
                actions: [].into(),
            }),
        ),
        (
            json!({"do": "batch", "edits": [{"do": "despawn", "id": 4}]}),
            Some(Command::Batch {
                edits: vec![Command::Despawn { id: Id(4) }],
            }),
        ),
        (
            json!({"do": "look", "from": {"eye": [0, 2, 5], "at": [0, 0, 0]}}),
            Some(Command::Look {
                camera: None,
                from: Some(Viewpoint {
                    eye: [0.0, 2.0, 5.0],
                    at: [0.0; 3],
                }),
            }),
        ),
        (
            json!({"do": "sculpt", "id": 1, "brush": "raise", "along": [[1, 0, 2]], "radius": 8, "strength": 0.5}),
            Some(Command::Sculpt {
                id: Id(1),
                brush: Brush::Raise,
                along: vec![[1.0, 0.0, 2.0]],
                radius: 8.0,
                strength: 0.5,
            }),
        ),
        (
            json!({"do": "sculpt", "id": 1, "brush": {"flatten": {}}, "along": [], "radius": 8, "strength": 1}),
            Some(Command::Sculpt {
                id: Id(1),
                brush: Brush::Flatten { height: None },
                along: vec![],
                radius: 8.0,
                strength: 1.0,
            }),
        ),
        (json!({"do": "step"}), None),
        (json!({"do": "step", "ticks": -1}), None),
        (json!({"do": "despawn", "id": 1, "extra": true}), None),
        (json!({"do": "fly"}), None),
        (json!({}), None),
    ];
    for (json, expected) in rows {
        let read = serde_json::from_value(json.clone()).ok();
        assert_eq!(read, expected, "{json}");
    }
}

/// The MCP server makes one tool from each variant, so each needs a name, a description and an object schema.
#[test]
fn every_command_describes_itself() {
    let schema = schema_for!(Command).to_value();
    let variants = schema["oneOf"].as_array().expect("one schema a command");
    assert!(!variants.is_empty());
    for variant in variants {
        assert!(
            variant["properties"]["do"]["const"].is_string(),
            "{variant}"
        );
        assert!(variant["description"].is_string(), "{variant}");
        assert_eq!(variant["type"], "object", "{variant}");
    }
}

#[test]
fn a_client_gets_its_answers_news_and_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("engine.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let engine = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut incoming = BufReader::new(stream.try_clone().unwrap());
        let mut outgoing = stream;
        let log = Log {
            level: Level::Info,
            from: "test".into(),
            text: "two\nlines".into(),
        };
        write_message(&mut outgoing, &FromEngine::News(Event::Log(log))).unwrap();
        let results = [
            Ok(Reply::Spawned(Id(7))),
            Ok(Reply::Done),
            Err(CommandError::NoEntity(Id(9))),
        ];
        for result in results {
            let Request { number, .. } = read_message(&mut incoming).unwrap().unwrap();
            // Nobody asked for this one: it is dropped.
            let stray = FromEngine::Answer {
                number: number + 100,
                result: Ok(Reply::Done),
            };
            write_message(&mut outgoing, &stray).unwrap();
            write_message(&mut outgoing, &FromEngine::Answer { number, result }).unwrap();
        }
        // The last request is read and never answered.
        read_message::<Value>(&mut incoming).unwrap().unwrap();
    });

    let (client, events) = Client::connect(&path).unwrap();
    assert!(matches!(
        client.call(Command::Status {}),
        Ok(Reply::Spawned(Id(7)))
    ));
    assert!(matches!(client.call(Command::Undo {}), Ok(Reply::Done)));
    assert!(matches!(
        client.call(Command::Despawn { id: Id(9) }),
        Err(ClientError::Refused(CommandError::NoEntity(Id(9))))
    ));
    assert!(
        matches!(client.call(Command::Quit {}), Err(ClientError::Gone)),
        "unanswered"
    );
    assert!(
        matches!(client.call(Command::Status {}), Err(ClientError::Gone)),
        "after the end"
    );
    let news: Vec<_> = events.iter().collect();
    assert!(matches!(&news[..], [Event::Log(Log { text, .. })] if text == "two\nlines"));
    engine.join().unwrap();
}

/// The stand-in reads and never answers: only a limit ends the wait.
#[test]
fn a_call_with_a_limit_gives_up_on_a_silent_engine() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("engine.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let (client, _events) = Client::connect(&path).unwrap();
    let (_silent, _) = listener.accept().unwrap();
    for limit in [
        std::time::Duration::ZERO,
        std::time::Duration::from_millis(1),
    ] {
        assert!(
            matches!(client.call_within(Command::Status {}, limit), Err(ClientError::Slow(after)) if after == limit),
            "{limit:?}"
        );
    }
}

/// A client that knows nothing of gestures sends none, and gets none in its way.
#[test]
fn a_gesture_is_optional_on_the_wire() {
    let command = Command::Undo {};
    let rows = [
        (None, json!({"number": 1, "command": {"do": "undo"}})),
        (
            Some(7),
            json!({"number": 1, "command": {"do": "undo"}, "gesture": 7}),
        ),
    ];
    for (gesture, wire) in rows {
        let request = Request {
            number: 1,
            command: command.clone(),
            gesture,
        };
        assert_eq!(serde_json::to_value(&request).unwrap(), wire);
        assert_eq!(serde_json::from_value::<Request>(wire).unwrap(), request);
    }
}
