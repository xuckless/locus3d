//! The built server, spoken to over stdio as an MCP client does, with a stand-in engine on a unix socket.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command as Process, Stdio};
use std::thread;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{linked_engine, script, stand_in};
use locus_protocol::*;
use schemars::schema_for;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The server process and its own runtime directory, where it looks for engines.
struct Server {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    runtime: TempDir,
    asked: u64,
}

impl Server {
    fn start(vars: &[(&str, &Path)]) -> Self {
        let runtime = tempfile::tempdir().unwrap();
        let mut child = Process::new(env!("CARGO_BIN_EXE_locus-mcp"))
            .env("XDG_RUNTIME_DIR", runtime.path())
            .envs(vars.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Self {
            to: child.stdin.take(),
            from: BufReader::new(child.stdout.take().unwrap()),
            child,
            runtime,
            asked: 0,
        };
        let hello = server.ask(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
        );
        assert!(
            hello["result"]["capabilities"]["tools"].is_object(),
            "{hello}"
        );
        server.tell(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        server
    }

    fn socket(&self, name: &str) -> PathBuf {
        self.runtime.path().join("locus3d").join(name)
    }

    fn tell(&mut self, message: Value) {
        writeln!(self.to.as_mut().unwrap(), "{message}").unwrap();
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.asked += 1;
        self.tell(json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params}));
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).expect(&line);
        assert_eq!(answer["id"], self.asked, "{answer}");
        answer
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let answer = self.ask("tools/call", json!({"name": name, "arguments": arguments}));
        assert!(answer["result"].is_object(), "{name}: {answer}");
        answer["result"].clone()
    }

    /// Calls and expects a tool error that says `part`.
    fn refused(&mut self, name: &str, arguments: Value, part: &str) {
        let result = self.call(name, arguments);
        assert_eq!(result["isError"], true, "{name}: {result}");
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(part), "{name}: {part:?} not in {text:?}");
    }

    /// Closes stdin, which is how an MCP client ends a server.
    fn end(&mut self) {
        drop(self.to.take());
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Already gone after `end`.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn every_command_is_a_tool() {
    let mut server = Server::start(&[]);
    let listed = server.ask("tools/list", json!({}))["result"]["tools"].clone();
    let listed = listed.as_array().unwrap();
    let schema = schema_for!(Command).to_value();
    let commands: Vec<&str> = schema["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| variant["properties"]["do"]["const"].as_str().unwrap())
        .collect();
    let own = [
        "engine_list",
        "engine_connect",
        "engine_start",
        "engine_log",
    ];
    let names: Vec<&str> = listed.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, [commands.as_slice(), &own].concat());
    for tool in listed {
        let input = &tool["inputSchema"];
        assert_eq!(input["type"], "object", "{tool}");
        assert!(input["properties"]["do"].is_null(), "{tool}");
        assert!(tool["description"].as_str().unwrap().len() > 3, "{tool}");
    }
    let rows = [
        ("status", true, json!([])),
        ("get", true, json!(["id"])),
        ("look", true, json!([])),
        ("cast", true, json!(["from", "direction"])),
        ("batch", false, json!(["edits"])),
        ("despawn", false, json!(["id"])),
        ("screenshot", false, json!([])),
    ];
    for (name, read_only, required) in rows {
        let tool = listed.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(
            tool["annotations"]["readOnlyHint"] == true,
            read_only,
            "{name}"
        );
        if tool["inputSchema"]["required"].is_array() || required != json!([]) {
            assert_eq!(tool["inputSchema"]["required"], required, "{name}");
        }
    }
    // A batch takes a list of edits, and no schema refers to itself.
    let batch = listed.iter().find(|t| t["name"] == "batch").unwrap();
    let input = &batch["inputSchema"];
    assert_eq!(
        input["properties"]["edits"]["items"]["$ref"],
        "#/$defs/Edit"
    );
    let edits = &input["$defs"]["Edit"]["oneOf"];
    assert_eq!(edits.as_array().unwrap().len(), 8);
    assert!(!edits.to_string().contains("#/$defs/Edit"), "{edits}");
    assert!(!input.to_string().contains(r##""$ref":"#""##), "{input}");
    let get = listed.iter().find(|t| t["name"] == "get").unwrap();
    assert!(get["inputSchema"]["$defs"]["Id"].is_object(), "{get}");
    server.end();
}

#[test]
fn arguments_become_commands_and_replies_come_back() {
    let mut server = Server::start(&[]);
    let seen = stand_in(server.socket("1.sock"));
    let rows = [
        ("status", json!({}), Command::Status {}),
        ("get", json!({"id": 3}), Command::Get { id: Id(3) }),
        (
            "set",
            json!({"id": 3, "component": "Transform", "path": "translation.x", "value": 1.5}),
            Command::Set {
                id: Id(3),
                component: "Transform".into(),
                path: "translation.x".into(),
                value: json!(1.5),
            },
        ),
        ("step", json!({"ticks": 2}), Command::Step { ticks: 2 }),
        ("save", json!({}), Command::Save { path: None }),
        (
            "open",
            json!({"path": "level.bsn"}),
            Command::Open {
                path: std::env::current_dir().unwrap().join("level.bsn"),
            },
        ),
        (
            "batch",
            json!({"edits": [{"do": "despawn", "id": 3}]}),
            Command::Batch {
                edits: vec![Command::Despawn { id: Id(3) }],
            },
        ),
        (
            "hold",
            json!({"keys": ["KeyW"]}),
            Command::Hold {
                keys: vec!["KeyW".into()],
                buttons: vec![],
                pointer: [0.0, 0.0],
                actions: [].into(),
            },
        ),
        (
            "look",
            json!({"from": {"eye": [0, 1, 2], "at": [0, 0, 0]}}),
            Command::Look {
                camera: None,
                from: Some(Viewpoint {
                    eye: [0.0, 1.0, 2.0],
                    at: [0.0, 0.0, 0.0],
                }),
            },
        ),
        (
            "cast",
            json!({"from": [0, 1, 0], "direction": [0, -1, 0]}),
            Command::Cast {
                from: [0.0, 1.0, 0.0],
                direction: [0.0, -1.0, 0.0],
            },
        ),
        // The tool's name decides, whatever the arguments claim.
        ("pause", json!({"do": "quit"}), Command::Pause {}),
    ];
    for (name, arguments, command) in rows {
        let result = server.call(name, arguments);
        assert_eq!(result["isError"], false, "{name}: {result}");
        assert_eq!(seen.recv().unwrap(), command);
    }
    let spawned = server.call("spawn", json!({}));
    let expected = json!({"is": "spawned", "value": 7});
    assert_eq!(spawned["structuredContent"], expected);
    let text = spawned["content"][0]["text"].as_str().unwrap();
    assert_eq!(serde_json::from_str::<Value>(text).unwrap(), expected);
    server.end();
}

#[test]
fn failures_are_tool_errors_that_say_what_to_do() {
    let mut server = Server::start(&[]);
    server.refused("status", json!({}), "engine_start");
    fs::create_dir_all(server.socket("")).unwrap();
    fs::write(server.socket("left-over.sock"), "").unwrap();
    server.refused("status", json!({}), "no engine is running");
    let _first = stand_in(server.socket("1.sock"));
    let rows = [
        ("undo", json!({}), "nothing to undo or redo"),
        ("step", json!({}), "ticks"),
        ("step", json!({"ticks": -1}), "Expected"),
        ("get", json!({"id": "three"}), "Expected"),
        ("despawn", json!({"id": 1, "extra": true}), "extra"),
        ("screenshot", json!({"path": 4}), "Expected"),
        ("engine_connect", json!({}), "socket"),
        (
            "engine_connect",
            json!({"socket": "/nowhere"}),
            "no engine answers",
        ),
        ("engine_start", json!({"scene": 1}), "scene"),
    ];
    for (name, arguments, part) in rows {
        server.refused(name, arguments, part);
    }
    let unknown = server.ask("tools/call", json!({"name": "fly"}));
    assert!(
        unknown["error"]["message"]
            .as_str()
            .unwrap()
            .contains("fly"),
        "{unknown}"
    );
    server.end();
}

#[test]
fn engines_are_chosen_and_missed() {
    let mut server = Server::start(&[]);
    let _first = stand_in(server.socket("1.sock"));
    let second = stand_in(server.socket("2.sock"));
    fs::write(server.socket("left-over.sock"), "").unwrap();
    server.refused("status", json!({}), "engine_connect");

    let listed = server.call("engine_list", json!({}))["structuredContent"]["engines"].clone();
    let listed = listed.as_array().unwrap();
    assert_eq!(listed.len(), 3);
    for engine in listed {
        let answers = !engine["socket"]
            .as_str()
            .unwrap()
            .ends_with("left-over.sock");
        assert_eq!(engine["answers"], answers, "{engine}");
        assert_eq!(engine["in_use"], false, "{engine}");
    }

    let socket = server.socket("2.sock");
    server.call("engine_connect", json!({"socket": socket}));
    server.call("redo", json!({}));
    assert!(second.try_iter().any(|command| command == Command::Redo {}));

    // The chosen engine ends: the next call says so, and the one after finds the other.
    server.call("quit", json!({}));
    server.refused("status", json!({}), "is gone");
    assert_eq!(server.call("status", json!({}))["isError"], false);
    server.call("quit", json!({}));
    server.refused("status", json!({}), "engine_start");
    server.refused("status", json!({}), "no engine is running");
    server.end();
}

#[test]
fn script_errors_reach_the_log() {
    let mut server = Server::start(&[]);
    let _engine = stand_in(server.socket("1.sock"));
    server.call("play", json!({}));
    // The event travels beside the answer, so it may arrive just after.
    let events = loop {
        let log = server.call("engine_log", json!({}));
        let events = log["structuredContent"]["events"].clone();
        if events != json!([]) {
            break events;
        }
        thread::yield_now();
    };
    assert_eq!(
        events,
        json!([{"event": "log", "value": {"level": "error", "from": "door.ts", "text": "no such door"}}])
    );
    server.end();
}

#[test]
fn a_screenshot_comes_back_shrunk() {
    let mut server = Server::start(&[]);
    let _engine = stand_in(server.socket("1.sock"));
    let out = server.runtime.path().join("mine.png");
    for arguments in [json!({}), json!({"path": out})] {
        let result = server.call("screenshot", arguments);
        assert_eq!(result["isError"], false, "{result}");
        let path = result["structuredContent"]["path"].as_str().unwrap();
        assert!(Path::new(path).starts_with(server.runtime.path()), "{path}");
        let picture = &result["content"][1];
        assert_eq!(picture["mimeType"], "image/png");
        let png = STANDARD.decode(picture["data"].as_str().unwrap()).unwrap();
        let shown = image::load_from_memory(&png).unwrap();
        assert_eq!((shown.width(), shown.height()), (1568, 100));
        assert_eq!(
            image::open(path).unwrap().width(),
            3136,
            "the file keeps its size"
        );
    }
    server.end();
}

/// A `locus-engine` that is a shell script: its socket is a link to a stand-in's.
#[test]
fn a_started_engine_ends_with_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.sock");
    let seen = stand_in(real.clone());
    let pid_file = dir.path().join("pid");
    let engine = linked_engine(dir.path(), &real, &pid_file);
    let broken = script(dir.path(), "broken", "echo no GPU here >&2; exit 1");
    let missing = dir.path().join("missing");

    for (program, part) in [(&broken, "no GPU here"), (&missing, "LOCUS_ENGINE")] {
        let mut server = Server::start(&[("LOCUS_ENGINE", program)]);
        server.refused("engine_start", json!({}), part);
        server.end();
    }

    let mut server = Server::start(&[("LOCUS_ENGINE", &engine)]);
    let scene = dir.path().join("level.bsn");
    let started = server.call("engine_start", json!({"scene": scene}));
    assert_eq!(started["isError"], false, "{started}");
    assert!(seen.try_iter().any(|command| command
        == Command::Open {
            path: scene.clone()
        }));
    let pid = fs::read_to_string(pid_file).unwrap();
    let process = PathBuf::from("/proc").join(pid.trim());
    assert!(process.exists());
    server.end();
    assert!(!process.exists(), "the engine outlived the server");
}
