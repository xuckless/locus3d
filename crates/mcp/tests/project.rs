//! New projects in the real engine: their playtest passes, and all that their `AGENTS.md` shows is run as it stands there.
//! The engine is the one beside `locus`, which `cargo nextest run` builds with it. It needs a Vulkan driver.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output};

use tempfile::TempDir;

const LANGUAGES: [(&str, &[&str]); 2] =
    [("ts", &["new", "game"]), ("rs", &["new", "game", "--rust"])];

/// A directory for a project, "game", which is the runtime directory of its engines too.
struct Desk(TempDir);

impl Desk {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn game(&self) -> PathBuf {
        self.0.path().join("game")
    }

    /// A command as someone with `locus` in their PATH would give it.
    fn command(&self, program: &str, args: &[&str], at: &Path) -> Process {
        let programs = Path::new(env!("CARGO_BIN_EXE_locus")).parent().unwrap();
        let path = std::env::var("PATH").unwrap();
        let mut command = Process::new(program);
        command
            .args(args)
            .current_dir(at)
            .env("PATH", format!("{}:{path}", programs.display()))
            .env("XDG_RUNTIME_DIR", self.0.path())
            // With the list of the projects that are allowed.
            .env("XDG_DATA_HOME", self.0.path())
            .env_remove("LOCUS_ENGINE");
        command
    }

    fn succeeds(&self, program: &str, args: &[&str], at: &Path) -> String {
        let engine = Path::new(env!("CARGO_BIN_EXE_locus")).with_file_name("locus-engine");
        assert!(
            engine.exists(),
            "cargo build -p locus-engine makes the engine that this test needs"
        );
        let output = self.command(program, args, at).output().unwrap();
        assert!(output.status.success(), "{args:?}: {}", text(&output));
        text(&output)
    }

    /// Plays these lines in the project.
    fn plays(&self, lines: &str) {
        fs::write(self.game().join("test.jsonl"), lines).unwrap();
        self.succeeds("locus", &["run", "test.jsonl"], &self.game());
    }
}

impl Drop for Desk {
    /// An engine that a failed test has left.
    fn drop(&mut self) {
        let _ = (self.command("locus", &["do", r#"{"do": "quit"}"#], self.0.path())).output();
    }
}

fn text(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .concat()
}

/// The language and text of each block of code.
fn blocks(guide: &str) -> Vec<(&str, &str)> {
    let blocks = guide.split("```").skip(1).step_by(2);
    blocks
        .map(|block| block.split_once('\n').unwrap())
        .collect()
}

#[test]
fn all_that_the_guide_shows_works() {
    for (extension, args) in LANGUAGES {
        let desk = Desk::new();
        let game = desk.game();
        desk.succeeds("locus", args, desk.0.path());
        desk.succeeds("locus", &["run", "playtest.jsonl"], &game);

        let read = |file: &str| fs::read_to_string(game.join(file)).unwrap();
        let guide = read("AGENTS.md");
        for file in [
            "AGENTS.md",
            "README.md",
            "scenes/main.bsn",
            "scenes/coin.bsn",
            "playtest.jsonl",
        ] {
            let other = match extension {
                "rs" => ".ts\"",
                _ => ".rs\"",
            };
            for left in ["{name}", "{guide}", other] {
                assert!(!read(file).contains(left), "{file} says {left}");
            }
        }
        let blocks = blocks(&guide);
        let kinds: Vec<&str> = blocks.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(
            kinds,
            [
                "sh", "sh", "bsn", "json", "json", "json", "json", "json", extension, "sh", "sh",
                "jsonl", "sh"
            ]
        );
        let behaviour = blocks.iter().find(|(_, code)| code.contains("\"do\": {"));
        fs::create_dir(game.join("behaviours")).unwrap();
        let guard = game.join("behaviours/guard.behaviour.json");
        fs::write(guard, behaviour.unwrap().1).unwrap();
        for (kind, code) in blocks {
            match kind {
                "sh" => {
                    desk.succeeds("sh", &["-ec", code], &game);
                }
                "bsn" => {
                    fs::write(game.join("scenes/guide.bsn"), code).unwrap();
                    desk.plays(
                        r#"{"do": "open", "path": "scenes/guide.bsn"}
{"do": "pause"}
{"do": "step", "ticks": 60}
{"command": {"do": "get", "id": 1}, "expect": {"value": {"name": "Player", "components": {"Transform": {"translation": [0, 0.91, 0]}}}}, "within": 0.01}"#,
                    );
                }
                "jsonl" => desk.plays(code),
                // The scripts play it.
                "json" if code.contains("parts") => {
                    fs::create_dir_all(game.join("assets/effects")).unwrap();
                    fs::write(game.join("assets/effects/dust.effect.json"), code).unwrap();
                    // Two samples of silence.
                    let sound = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0";
                    fs::create_dir(game.join("assets/sounds")).unwrap();
                    fs::write(game.join("assets/sounds/jump.wav"), sound).unwrap();
                }
                // The engine's own tests take them, as they need a model and pictures, and a behaviour goes with a script.
                "json" => {}
                _ => {
                    for function in read("locus.d.ts").split("export function ").skip(1) {
                        let camel = function.split(['(', '<']).next().unwrap();
                        // Rust has the same names in its own style, and `query` for both.
                        let snake: String = (camel.chars())
                            .flat_map(|c| {
                                [
                                    c.is_uppercase().then_some('_'),
                                    Some(c.to_ascii_lowercase()),
                                ]
                            })
                            .flatten()
                            .collect();
                        let known = [camel, &snake]
                            .iter()
                            .any(|name| code.contains(&format!("{name}(")));
                        let known = known
                            || (kind, camel) == ("rs", "queryWithout")
                            || code.contains(&format!("{snake}::<"));
                        assert!(known, "the {kind} example leaves out {camel}");
                    }
                    let file = format!("scripts/guide.{kind}");
                    fs::write(game.join(&file), code).unwrap();
                    desk.plays(&format!(
                        r#"{{"do": "open", "path": "scenes/main.bsn"}}
{{"do": "insert", "id": 1, "components": {{"Script": {{"file": "{file}"}}, "Connections": [{{"signal": "ticked", "target": 1, "function": "heard"}}]}}}}
{{"do": "pause"}}
{{"do": "hold", "actions": {{"jump": 1}}, "pointer": [1, 2]}}
{{"do": "step", "ticks": 2}}
{{"do": "hold"}}
{{"do": "step", "ticks": 2}}
{{"command": {{"do": "scripts"}}, "expect": {{"value": [{{"state": "running"}}, {{"file": "{file}", "state": "running", "error": null}}, {{"state": "running"}}]}}}}
{{"command": {{"do": "connections"}}, "expect": {{"value": [{{"error": null}}, {{"error": null}}]}}}}"#
                    ));
                    desk.plays(&format!(
                        r#"{{"do": "open", "path": "scenes/main.bsn"}}
{{"do": "insert", "id": 1, "components": {{"Script": {{"file": "{file}"}}, "Navigator": {{}}, "Senses": {{}}, "Behaviour": {{"file": "behaviours/guard.behaviour.json", "marks": {{"round": [0]}}}}}}}}
{{"command": {{"do": "behaviours"}}, "expect": {{"value": [{{"entities": [1], "error": null}}]}}}}
{{"do": "pause"}}
{{"do": "step", "ticks": 6}}
{{"command": {{"do": "get", "id": 1}}, "expect": {{"value": {{"components": {{"Thoughts": {{"noticed": null}}}}}}}}}}"#
                    ));
                }
            }
        }
    }
}

#[test]
fn a_project_is_made_whole_or_not_at_all() {
    let desk = Desk::new();
    let at = desk.0.path();
    let refused = |engine: Option<&str>, part: &str| {
        let mut command = desk.command("locus", &["new", "game"], at);
        if let Some(engine) = engine {
            command.env("LOCUS_ENGINE", engine);
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        assert!(text(&output).contains(part), "{}", text(&output));
    };
    refused(
        Some("/nowhere/locus-engine"),
        "/nowhere/locus-engine can't be run",
    );
    refused(Some("false"), "false ended with");
    assert!(!desk.game().exists());

    fs::create_dir(desk.game()).unwrap();
    let mine = desk.game().join("AGENTS.md");
    fs::write(&mine, "mine").unwrap();
    refused(None, "game is not empty");
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
    assert_eq!(fs::read_dir(desk.game()).unwrap().count(), 1);
}

/// The program is one that does nothing: the engine plays the files in its place, as it would play a project.
#[test]
fn a_package_has_all_that_its_game_needs() {
    let players = tempfile::tempdir().unwrap();
    let player = players.path().join("x86_64-unknown-linux-gnu");
    fs::create_dir_all(player.join("notices")).unwrap();
    fs::write(player.join("locus-player"), "a program").unwrap();
    fs::write(player.join("notices/crates.txt"), "all licences").unwrap();
    for (extension, args) in LANGUAGES {
        let desk = Desk::new();
        let game = desk.game();
        desk.succeeds("locus", args, desk.0.path());
        let package = |args: &[&str]| {
            let mut command = desk.command("locus", &[&["package"], args].concat(), &game);
            command.env("LOCUS_PLAYERS", players.path());
            command.output().unwrap()
        };
        desk.succeeds("locus", &["trust", "--not"], &game);
        for (args, why) in [
            (
                &["--target", "windows"][..],
                "there is no program that plays games on windows",
            ),
            (
                &["--target", "amiga"],
                "there is no target \"amiga\", only linux",
            ),
        ] {
            let output = package(args);
            assert!(
                !output.status.success() && text(&output).contains(why),
                "{}",
                text(&output)
            );
        }
        assert!(text(&package(&[])).contains("`locus trust`"));
        desk.succeeds("locus", &["trust"], &game);
        fs::write(game.join("game.json"), r#"{"name": "Coin Run"}"#).unwrap();
        // Twice, as the second takes the place of the first.
        for _ in 0..2 {
            let output = package(&["--out", "../out"]);
            assert!(output.status.success(), "{}", text(&output));
        }
        let out: Vec<_> = fs::read_dir(desk.0.path().join("out")).unwrap().collect();
        assert_eq!(out.len(), 1, "nothing half done is left");
        let made = desk.0.path().join("out/Coin Run-linux");
        let read = |file: &str| fs::read_to_string(made.join(file)).unwrap();
        assert_eq!(read("Coin Run"), "a program");
        assert_eq!(read("notices/crates.txt"), "all licences");
        assert!(read("data/packed.json").contains("scenes/main.bsn"));
        for left in ["AGENTS.md", "playtest.jsonl", "locus.d.ts", ".gitignore"] {
            assert!(!made.join("data").join(left).exists(), "{left}");
        }
        let script = fs::read(made.join(format!("data/scripts/player.{extension}"))).unwrap();
        let source = fs::read(game.join(format!("scripts/player.{extension}"))).unwrap();
        assert_ne!(script, source, "it is compiled");

        // Its scripts are programs already, so it is no more trusted than a project.
        desk.succeeds(
            "locus",
            &["trust", "out/Coin Run-linux/data"],
            desk.0.path(),
        );
        // Away from the project, as nothing of it may be needed.
        let playtest = desk.0.path().join("playtest.jsonl");
        fs::rename(game.join("playtest.jsonl"), &playtest).unwrap();
        fs::remove_dir_all(&game).unwrap();
        let playtest = playtest.to_str().unwrap();
        desk.succeeds("locus", &["run", playtest], &made.join("data"));
    }
}

/// With empty files in the place of NVIDIA's libraries.
#[test]
fn a_game_with_dlss_is_packed_only_with_what_that_asks_for() {
    const LIBRARY: &str = "libnvidia-ngx-dlss.so.1";
    let desk = Desk::new();
    let game = desk.game();
    desk.succeeds("locus", &["new", "game"], desk.0.path());
    let player = desk.0.path().join("players/x86_64-unknown-linux-gnu");
    fs::create_dir_all(player.join("notices")).unwrap();
    fs::write(player.join("locus-player"), "a program").unwrap();
    fs::write(game.join("assets").join(LIBRARY), "").unwrap();
    fs::write(game.join("nvngx_dlss.dll"), "").unwrap();
    let package = || {
        let mut command = desk.command("locus", &["package", "--out", "../out"], &game);
        command.env("LOCUS_PLAYERS", desk.0.path().join("players"));
        let output = command.output().unwrap();
        (output.status.success(), text(&output))
    };
    let made = desk.0.path().join("out/game-linux");
    let (done, said) = package();
    assert!(done, "{said}");
    let is_there = |file: &str| made.join(file).exists();
    assert!(!is_there("data/nvngx_dlss.dll") && !is_there(&format!("data/assets/{LIBRARY}")));

    fs::remove_dir_all(&made).unwrap();
    let program = format!("a program\0{}\0", locus_project::WITH_DLSS);
    fs::write(player.join("locus-player"), program).unwrap();
    let refused = |missing: &[&str]| {
        let (done, said) = package();
        assert!(!done && !made.exists());
        for part in ["libraries", "dlss-notice.txt", "dlss.json"] {
            assert_eq!(
                said.contains(part),
                missing.contains(&part),
                "{part}: {said}"
            );
        }
    };
    refused(&["libraries", "dlss-notice.txt", "dlss.json"]);
    fs::write(player.join(LIBRARY), "").unwrap();
    // The library alone tells too.
    fs::write(player.join("locus-player"), "a program").unwrap();
    refused(&["dlss-notice.txt", "dlss.json"]);
    let notice = game.join("dlss-notice.txt");
    let known_by = |id: &str| {
        fs::write(game.join("dlss.json"), format!(r#"{{"project": "{id}"}}"#)).unwrap();
    };
    fs::write(&notice, " \n").unwrap();
    known_by("369AE124-3b44-4508-a5d2-572fdc6e7e43");
    refused(&["dlss-notice.txt", "dlss.json"]);
    known_by("00000000-0000-4000-8000-000000000001");
    refused(&["dlss-notice.txt"]);
    fs::write(&notice, "notices").unwrap();
    let (done, said) = package();
    assert!(done, "{said}");
    assert!(is_there(LIBRARY) && is_there("dlss-notice.txt"));
}

#[test]
fn a_project_from_elsewhere_runs_nothing_until_it_is_allowed() {
    let desk = Desk::new();
    let (at, game) = (desk.0.path(), desk.game());
    desk.succeeds("locus", &["new", "game"], at);
    let theirs = at.join("theirs");
    fs::rename(&game, &theirs).unwrap();
    let start = |scene: &str| desk.succeeds("locus", &["start", scene], &theirs);
    let tell = |command: &str| desk.succeeds("locus", &["do", command], &theirs);
    let scripts = r#"{"do": "scripts"}"#;

    assert!(start("scenes/main.bsn").contains("locus trust"));
    // Everything else is as ever.
    assert!(tell(r#"{"do": "query"}"#).contains("Player"));
    assert!(tell(r#"{"do": "status"}"#).contains(r#""trusted":false"#));
    let refused = tell(scripts);
    assert!(refused.contains("not made on this machine"), "{refused}");
    assert!(refused.contains(r#""state":"failed""#), "{refused}");
    // The engine that is there goes on with it.
    desk.succeeds("locus", &["trust"], &theirs);
    tell(r#"{"do": "status"}"#);
    let allowed = tell(scripts);
    assert!(!allowed.contains("not made on this machine"), "{allowed}");
    assert!(tell(r#"{"do": "status"}"#).contains(r#""trusted":true"#));
    tell(r#"{"do": "quit"}"#);

    desk.succeeds("locus", &["trust", "--not", "theirs"], at);
    let game = r#"{"name": "a", "scene": "scenes/main.bsn", "commands": false}"#;
    let pack = [
        "--pack",
        "linux",
        "x86_64-unknown-linux-gnu",
        "../out",
        game,
    ];
    let output = desk.command("locus-engine", &pack, &theirs);
    let output = { output }.output().unwrap();
    assert!(!output.status.success(), "it compiles the scripts");
    assert!(text(&output).contains("locus trust"), "{}", text(&output));
}

#[test]
#[ignore = "needs tsc"]
fn the_typescript_has_no_type_errors() {
    let desk = Desk::new();
    let game = desk.game();
    desk.succeeds("locus", &["new", "game"], desk.0.path());
    let guide = fs::read_to_string(game.join("AGENTS.md")).unwrap();
    let blocks = blocks(&guide);
    let (_, code) = blocks.iter().find(|(kind, _)| *kind == "ts").unwrap();
    fs::write(game.join("scripts/guide.ts"), code).unwrap();
    desk.succeeds("tsc", &["-p", "."], &game);
}
