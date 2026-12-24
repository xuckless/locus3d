//! Models made from words and pictures: by a stand-in, by a program of the person's own, and what is refused.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;
use std::path::PathBuf;

use common::Engine;
use locus_engine::making::Generator;
use locus_engine::script::Project;
use locus_engine::trust::Trust;
use locus_protocol::{Made, MadeState, ModelsMade, Reply};
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

struct Stage {
    engine: Engine,
    dir: TempDir,
}

impl Stage {
    /// With a good model and a broken one in the project, and nobody yet who makes others.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        fs::create_dir(&project).unwrap();
        put(
            &project,
            "crate.glb",
            &glb(json!([{"name": "Lid", "mesh": 0}]), json!({})),
        );
        put(&project, "broken.glb", b"glTF, but no more");
        let mut engine = Engine::new();
        engine.0.insert_resource(Project(project));
        // Whatever the machine has that runs this.
        engine.0.insert_resource(Generator(None));
        Self { engine, dir }
    }

    fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }

    fn stand_in(&self, models: Value) {
        let setting = json!({"stand_in": "made.json"}).to_string();
        fs::write(self.project().join("generator.json"), setting).unwrap();
        let models = json!({"models": models}).to_string();
        fs::write(self.project().join("made.json"), models).unwrap();
    }

    fn list(&mut self, wait: bool) -> ModelsMade {
        let list = self.engine.call(json!({"do": "models_made", "wait": wait}));
        let Reply::ModelsMade(list) = list else {
            panic!("{list:?}");
        };
        list
    }

    /// What became of a model, once all are made.
    fn made(&mut self, file: &str) -> MadeState {
        let models = self.list(true).models;
        let made = models.into_iter().find(|made| made.file == file);
        made.unwrap().state
    }

    fn asset(&self, file: &str) -> PathBuf {
        self.project().join("assets").join(file)
    }
}

#[test]
fn a_stand_in_makes_models_with_their_licence_beside_them() {
    let mut stage = Stage::new();
    stage.stand_in(json!([
        {"to": "crate", "model": "assets/crate.glb", "licence": "CC0-1.0"},
        {"to": "barrel", "model": "assets/crate.glb"},
        {"to": "ghost", "fail": "I can't see it"},
        {"to": "broken", "model": "assets/broken.glb"},
        {"to": "secret", "model": "../secret.glb"},
    ]));
    fs::write(stage.project().join("sketch.png"), "a picture").unwrap();
    let rows = [
        ("An old CRATE.", None, "CC0-1.0"),
        ("a barrel", Some("sketch.png"), "Not known"),
        ("a ghost", None, "I can't see it"),
        ("something broken", None, "no good model"),
        ("a secret", None, "not inside the project"),
        ("a horse", None, "no model for this"),
    ];
    for (at, (text, image, _)) in rows.iter().enumerate() {
        let file = format!("made/{at}.glb");
        stage
            .engine
            .call(json!({"do": "make_model", "file": file, "text": text, "image": image}));
    }
    for (at, (text, image, expected)) in rows.into_iter().enumerate() {
        let file = format!("made/{at}.glb");
        let (model, note) = (
            stage.asset(&file),
            stage.asset(&format!("made/{at}.licence.txt")),
        );
        match stage.made(&file) {
            MadeState::Done => {
                assert!(model.exists(), "{text}");
                let note = fs::read_to_string(note).unwrap();
                let parts = [text, expected, image.unwrap_or_default(), "made.json"];
                assert!(parts.iter().all(|part| note.contains(part)), "{note}");
            }
            MadeState::Failed(why) => {
                assert!(why.contains(expected), "{text}: {why}");
                assert!(!model.exists() && !note.exists(), "{text}");
            }
            state => panic!("{text}: {state:?}"),
        }
    }
    assert_eq!(stage.made("made/1.glb"), MadeState::Done);
    // It is a model as any other.
    stage.engine.spawn(json!({"Model": "made/0.glb"}));
    let from = json!({"eye": [0, 3, 9], "at": [0, 0, 0]});
    let seen = stage.engine.call(json!({"do": "look", "from": from}));
    let Reply::Seen(seen) = seen else {
        panic!("{seen:?}");
    };
    assert_eq!(seen.len(), 1);
    // One that failed can be asked for again, or forgotten.
    stage
        .engine
        .call(json!({"do": "make_model", "file": "made/2.glb", "text": "crate"}));
    assert_eq!(stage.made("made/2.glb"), MadeState::Done);
    stage
        .engine
        .call(json!({"do": "stop_making", "file": "made/3.glb"}));
    assert_eq!(stage.list(false).models.len(), 5);
}

#[test]
fn what_can_not_be_made_is_refused() {
    let mut stage = Stage::new();
    let list = stage.list(false);
    assert!(list.maker.is_none() && list.error.unwrap().contains("LOCUS_GENERATOR"));
    let ask = |file: &str, more: Value| {
        let mut ask = json!({"do": "make_model", "file": file});
        let more = more.as_object().unwrap().clone();
        ask.as_object_mut().unwrap().extend(more);
        ask
    };
    let text = json!({"text": "a crate"});
    let none = stage.engine.refused(ask("a.glb", text.clone())).to_string();
    assert!(none.contains("LOCUS_GENERATOR"), "{none}");
    stage.stand_in(json!([{"model": "assets/crate.glb"}]));
    let picture = |path: &str| json!({"text": "a crate", "image": path});
    let rows = [
        ("../a.glb", text.clone(), "no .glb file"),
        ("a.gltf", text.clone(), "no .glb file"),
        ("crate.glb", text.clone(), "already"),
        ("a.glb", json!({"text": " "}), "no text and no image"),
        ("a.glb", picture("none.png"), "no picture"),
        ("a.glb", picture("../../etc/passwd"), "no picture"),
    ];
    for (file, more, expected) in rows {
        let error = stage.engine.refused(ask(file, more)).to_string();
        assert!(error.contains(expected), "{file}: {error}");
    }
    // A project says of no program that it makes models, nor from where outside of it the stand-in's come.
    for (setting, expected) in [
        (json!({"program": "/usr/bin/true"}), "unknown variant"),
        (json!({"stand_in": "/etc/made.json"}), "not inside"),
    ] {
        fs::write(stage.project().join("generator.json"), setting.to_string()).unwrap();
        let error = stage.engine.refused(ask("a.glb", text.clone()));
        assert!(error.to_string().contains(expected), "{error}");
    }
    stage.stand_in(json!([{"model": "assets/crate.glb"}]));
    stage.engine.0.insert_resource(Trust::Awaited(None));
    let error = stage.engine.refused(ask("a.glb", text)).to_string();
    assert!(error.contains("locus trust"), "{error}");
}

#[cfg(unix)]
mod program {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A shell script outside of the project that is the machine's program.
    fn set(stage: &mut Stage, script: &str) -> PathBuf {
        let program = stage.dir.path().join("maker");
        fs::write(&program, format!("#!/bin/sh\n{script}")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        stage
            .engine
            .0
            .insert_resource(Generator(Some(program.clone())));
        program
    }

    #[test]
    fn a_program_gets_the_order_and_gives_a_model() {
        let mut stage = Stage::new();
        // It takes its order apart as well as a shell can, and keeps it for this test.
        let program = set(
            &mut stage,
            r#"read -r order
echo "$order" > order.json
case "$order" in *ghost*) echo "no ghosts" >&2; exit 3;; *nothing*) exit 0;; esac
model=$(echo "$order" | sed 's/.*"model":"\([^"]*\)".*/\1/')
cp project/assets/crate.glb "$model"
echo "MIT, by the maker" > "$(dirname "$model")/licence.txt"
"#,
        );
        fs::write(stage.project().join("sketch.png"), "a picture").unwrap();
        // Nothing of it is for a shell to run.
        let text = "a \"crate\"; $(touch pwned)\nwith a lid";
        stage.engine.call(
            json!({"do": "make_model", "file": "a.glb", "text": text, "image": "sketch.png"}),
        );
        assert_eq!(stage.made("a.glb"), MadeState::Done);
        let order = fs::read_to_string(stage.dir.path().join("order.json")).unwrap();
        let order: Value = serde_json::from_str(&order).unwrap();
        let project = stage.project().canonicalize().unwrap();
        assert_eq!(order["text"], text);
        assert_eq!(order["image"], json!(project.join("sketch.png")));
        assert!(!stage.dir.path().join("pwned").exists());
        let note = fs::read_to_string(stage.asset("a.licence.txt")).unwrap();
        assert!(note.contains("MIT, by the maker"), "{note}");
        // Others will read it.
        let here = stage.dir.path().to_str().unwrap();
        assert!(
            note.contains("Made by: maker\n") && !note.contains(here),
            "{note}"
        );
        let title = program.canonicalize().unwrap().display().to_string();
        assert_eq!(stage.list(false).maker, Some(title));
        assert!(!stage.project().join(".locus/making").exists());

        for (file, text, expected) in [
            ("b.glb", "a ghost", "exit status: 3"),
            ("c.glb", "nothing", "wrote no model"),
        ] {
            stage
                .engine
                .call(json!({"do": "make_model", "file": file, "text": text}));
            let MadeState::Failed(why) = stage.made(file) else {
                panic!("{text}")
            };
            assert!(why.contains(expected), "{why}");
        }
    }

    #[test]
    fn a_program_within_the_project_is_not_started() {
        let mut stage = Stage::new();
        let within = stage.project().join("maker");
        fs::write(&within, "#!/bin/sh\ntouch started").unwrap();
        fs::set_permissions(&within, fs::Permissions::from_mode(0o755)).unwrap();
        let link = stage.dir.path().join("link");
        std::os::unix::fs::symlink(&within, &link).unwrap();
        for (program, expected) in [
            (within, "within the project"),
            (link, "within the project"),
            ("maker".into(), "a whole path"),
            ("/none/maker".into(), "not there"),
        ] {
            stage.engine.0.insert_resource(Generator(Some(program)));
            let error = stage
                .engine
                .refused(json!({"do": "make_model", "file": "a.glb", "text": "a crate"}));
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    #[test]
    fn one_is_made_after_the_other_and_can_be_stopped() {
        let mut stage = Stage::new();
        // Its child would hold what it says open if it went on.
        set(&mut stage, "touch started\nsleep 1000 &\nwait\n");
        for file in ["a.glb", "b.glb", "c.glb"] {
            stage
                .engine
                .call(json!({"do": "make_model", "file": file, "text": "a crate"}));
        }
        let twice = stage
            .engine
            .refused(json!({"do": "make_model", "file": "a.glb", "text": "a crate"}));
        assert!(twice.to_string().contains("already"), "{twice}");
        let states = |models: &[Made]| -> Vec<(String, MadeState)> {
            let states = models
                .iter()
                .map(|made| (made.file.clone(), made.state.clone()));
            states.collect()
        };
        let (working, waiting) = (MadeState::Working, MadeState::Waiting);
        let models = stage.list(false).models;
        let expected = [
            ("a.glb", &working),
            ("b.glb", &waiting),
            ("c.glb", &waiting),
        ];
        let expected = expected.map(|(file, state)| (file.to_owned(), state.clone()));
        assert_eq!(states(&models), expected);
        for file in ["b.glb", "a.glb", "c.glb"] {
            stage
                .engine
                .call(json!({"do": "stop_making", "file": file}));
        }
        assert_eq!(stage.list(true).models, []);
        let error = stage
            .engine
            .refused(json!({"do": "stop_making", "file": "a.glb"}));
        assert!(error.to_string().contains("no model"), "{error}");
    }
}
