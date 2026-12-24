//! Pictures of files: when one is made and when it is still there. What draws here is a shell script, which writes the text
//! of the file into the picture.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use common::Engine;
use locus_engine::preview::Program;
use locus_engine::script::Project;
use locus_protocol::Reply;
use serde_json::json;

const DRAW: &str = "#!/bin/sh
[ \"$1\" = --preview ] || exit 2
echo \"$3\" >> drawn
if grep -q broken \"$3\"; then echo \"no picture: it is broken\" >&2; exit 1; fi
cat \"$3\" > \"$2\"
";

#[test]
fn a_picture_is_made_when_what_it_shows_is_new() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    let program = project.join("draw");
    fs::write(&program, DRAW).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir_all(project.join("assets")).unwrap();
    let mut engine = Engine::new();
    engine
        .0
        .insert_resource(Project(project.into()))
        .insert_resource(Program(program));
    let before = engine.status();

    const YARD: &str = r#"locus::Model("tree.glb") locus::Instance("shed.bsn") heights: "hills.png", Picture("sky.hdr"), file: "brick.material.json""#;
    const BRICK: &str = r#"{"pictures": {"color": "brick.png"}}"#;
    // What is written, the file asked for, and how many were drawn by then.
    let rows = [
        (("yard.bsn", YARD), "yard.bsn", 1),
        (("readme.md", "Hello"), "yard.bsn", 1),
        (("shed.bsn", "a shed"), "yard.bsn", 2),
        (("shed.bsn", "a shed"), "yard.bsn", 2),
        (("assets/tree.glb", "a tree"), "yard.bsn", 3),
        (("assets/tree.glb", "a tree"), "assets/tree.glb", 4),
        (("assets/hills.png", "hills"), "yard.bsn", 5),
        (("assets/sky.hdr", "a sky"), "yard.bsn", 6),
        (("assets/brick.material.json", BRICK), "yard.bsn", 7),
        (("assets/brick.png", "a brick"), "yard.bsn", 8),
        (
            ("assets/brick.png", "a brick"),
            "assets/brick.material.json",
            9,
        ),
        (
            ("assets/brick.png", "a new brick"),
            "assets/brick.material.json",
            10,
        ),
        (("yard.bsn", "an empty yard"), "yard.bsn", 11),
        (("shed.bsn", "another shed"), "yard.bsn", 11),
    ];
    for ((written, text), file, count) in rows {
        fs::write(project.join(written), text).unwrap();
        let Reply::Picture(path) = engine.call(json!({"do": "preview", "file": file})) else {
            panic!("a preview answers with a picture");
        };
        assert!(path.starts_with(project.join(".locus")), "{path:?}");
        let shown = fs::read_to_string(&path).unwrap();
        assert_eq!(shown, fs::read_to_string(project.join(file)).unwrap());
        let drawn = fs::read_to_string(project.join("drawn")).unwrap();
        assert_eq!(drawn.lines().count(), count, "{written}, then {file}");
        // The earlier ones are gone.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
    assert_eq!(engine.status(), before);

    fs::write(project.join("shed.bsn"), "broken").unwrap();
    let outside = Path::new("..").join(project.file_name().unwrap());
    let outside = outside.join("yard.bsn");
    let rows = [
        ("shed.bsn", "shed.bsn: it is broken"),
        ("gone.bsn", "No such file"),
        ("readme.md", "pictures of scenes, models, materials"),
        (
            outside.to_str().unwrap(),
            "pictures of scenes, models, materials",
        ),
    ];
    for (file, reason) in rows {
        let error = engine.refused(json!({"do": "preview", "file": file}));
        assert!(error.to_string().contains(reason), "{file}: {error}");
    }
}
