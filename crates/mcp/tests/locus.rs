//! The `locus` command line against a stand-in engine, each test with its own runtime directory.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::{Command as Process, Output};

use common::{linked_engine, script, stand_in};
use locus_protocol::Command;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A directory holding the runtime directory, the stand-in's socket and the engine script.
struct Desk {
    dir: TempDir,
    engine: PathBuf,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.sock");
        let engine = linked_engine(dir.path(), &real, &dir.path().join("pid"));
        Self { dir, engine }
    }

    fn locus(&self, args: &[&str]) -> Output {
        Process::new(env!("CARGO_BIN_EXE_locus"))
            .args(args)
            .current_dir(self.dir.path())
            .env("XDG_RUNTIME_DIR", self.dir.path())
            .env("LOCUS_ENGINE", &self.engine)
            .output()
            .unwrap()
    }

    /// Where the started engine's process shows.
    fn started(&self) -> PathBuf {
        let pid = fs::read_to_string(self.dir.path().join("pid")).unwrap();
        PathBuf::from("/proc").join(pid.trim())
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn single_commands() {
    let desk = Desk::new();
    let _engine = stand_in(desk.dir.path().join("locus3d/1.sock"));
    let _other = stand_in(desk.dir.path().join("other.sock"));
    let rows: &[(&[&str], bool, &str)] = &[
        (&["tools"], true, "batch (edits)"),
        (&["tools"], true, "screenshot (camera?, path, from?)"),
        (&["do", r#"{"do": "spawn"}"#], true, r#""value":7"#),
        (&["do", r#"{"do": "undo"}"#], false, "nothing to undo"),
        (&["do", r#"{"do": "fly"}"#], false, "not a command"),
        (&["do", "nonsense"], false, "expected"),
        (
            &["do", "--engine", "other.sock", r#"{"do": "redo"}"#],
            true,
            "done",
        ),
        (
            &["do", "--engine", "none.sock", r#"{"do": "redo"}"#],
            false,
            "no engine answers",
        ),
        (&["fly"], false, "usage"),
    ];
    for &(args, succeeds, part) in rows {
        let out = desk.locus(args);
        assert_eq!(out.status.success(), succeeds, "{args:?}: {out:?}");
        let said = text(if succeeds { &out.stdout } else { &out.stderr });
        assert!(said.contains(part), "{args:?}: {part:?} not in {said:?}");
    }
}

#[test]
fn a_playtest_stops_at_the_first_failure_and_says_where() {
    let status = r#"{"do": "status"}"#;
    let look = |expect: Value, within: Option<f64>| {
        let mut line = json!({"command": {"do": "look"}, "expect": expect});
        if let Some(within) = within {
            line["within"] = json!(within);
        }
        line.to_string()
    };
    let door =
        |distance: f64| json!({"is": "seen", "value": [{"name": "Door", "distance": distance}]});
    // The third line of a file, and what stderr says when it fails. The stand-in sees the door at 2.5.
    let rows: Vec<(String, Option<&str>)> = vec![
        (status.into(), None),
        (look(door(2.5), None), None),
        (look(door(2.5005), None), None),
        (look(door(2.6), None), Some("expected")),
        (look(door(2.6), Some(0.2)), None),
        (look(json!({"value": []}), None), Some("expected")),
        (
            look(json!({"value": [{"colour": 1}]}), None),
            Some("expected"),
        ),
        (look(json!({"is": "done"}), None), Some("expected")),
        (r#"{"do": "undo"}"#.into(), Some("nothing to undo")),
        (
            r#"{"command": {"do": "status"}, "expected": {}}"#.into(),
            Some("neither"),
        ),
        ("{".into(), Some("EOF")),
    ];
    for (line, failure) in rows {
        let desk = Desk::new();
        let commands = stand_in(desk.dir.path().join("real.sock"));
        let lines = format!("{status}\n\n{line}\n{{\"do\": \"redo\"}}\n");
        fs::write(desk.dir.path().join("test.jsonl"), lines).unwrap();
        let out = desk.locus(&["run", "test.jsonl"]);
        let reached_the_end = commands.try_iter().any(|c| c == Command::Redo {});
        assert_eq!(out.status.success(), failure.is_none(), "{line}: {out:?}");
        assert_eq!(reached_the_end, failure.is_none(), "{line}");
        if let Some(part) = failure {
            let said = text(&out.stderr);
            assert!(said.starts_with("test.jsonl:3: "), "{line}: {said}");
            assert!(said.contains(part), "{line}: {said}");
        }
        assert!(
            !desk.started().exists(),
            "{line}: the engine outlived the run"
        );
    }
}

#[test]
fn cook_hands_on_what_the_engine_says() {
    let mut desk = Desk::new();
    let engine = r#"echo "$*"; [ "$*" != "--cook android" ]"#;
    desk.engine = script(desk.dir.path(), "cooker", engine);
    let rows: [(&[&str], bool, &str); 2] = [
        (&["cook"], true, "--cook\n"),
        (&["cook", "--target", "android"], false, "--cook android\n"),
    ];
    for (args, succeeds, said) in rows {
        let out = desk.locus(args);
        assert_eq!((out.status.success(), text(&out.stdout)), (succeeds, said));
    }
}

#[test]
fn a_started_engine_stays() {
    let desk = Desk::new();
    let commands = stand_in(desk.dir.path().join("real.sock"));
    let out = desk.locus(&["start", "level.bsn"]);
    assert!(out.status.success(), "{out:?}");
    let started: Value = serde_json::from_slice(&out.stdout).unwrap();
    let path = desk.dir.path().join("level.bsn");
    assert!(
        commands
            .try_iter()
            .any(|c| c == Command::Open { path: path.clone() })
    );
    let process = desk.started();
    assert!(process.exists(), "the engine ended with locus");
    let socket = started["socket"].as_str().unwrap();
    let out = desk.locus(&["do", "--engine", socket, r#"{"do": "status"}"#]);
    assert!(out.status.success(), "{out:?}");
    // Ours to end: the script only sleeps.
    let pid = process.file_name().unwrap();
    assert!(Process::new("kill").arg(pid).status().unwrap().success());
}
