//! Makes a new project: a directory with a scene, a script, a playtest and what an agent has to know. The scenes, the
//! input, the TypeScript scripts and the playtest are those of `examples/runner`; the rest is in `template`.

mod package;
pub mod trust;

pub use package::{DLSS, TARGETS, Target, WITH_DLSS, Wish, package};

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, absolute};
use std::process::{Command, Output, Stdio};

/// What the first script is written in. A project can have scripts in both.
pub struct Language {
    extension: &'static str,
    /// The first scripts, by name.
    scripts: [(&'static str, &'static str); 3],
    /// The part of `AGENTS.md` about scripts.
    guide: &'static str,
}

pub const TYPESCRIPT: Language = Language {
    extension: "ts",
    scripts: [
        (
            "player",
            include_str!("../../../examples/runner/scripts/player.ts"),
        ),
        (
            "coin",
            include_str!("../../../examples/runner/scripts/coin.ts"),
        ),
        (
            "platform",
            include_str!("../../../examples/runner/scripts/platform.ts"),
        ),
    ],
    guide: include_str!("../template/typescript.md"),
};
/// Walks a `Character` by the actions of `input.json`.
pub const PLAYER: &str = TYPESCRIPT.scripts[0].1;
pub const RUST: Language = Language {
    extension: "rs",
    scripts: [
        ("player", include_str!("../template/player.rs")),
        ("coin", include_str!("../template/coin.rs")),
        ("platform", include_str!("../template/platform.rs")),
    ],
    guide: include_str!("../template/rust.md"),
};

/// Directories that a project has even while they are empty.
const DIRECTORIES: [&str; 3] = ["assets", "scenes", "scripts"];

const INPUT: &str = "input.json";

/// The files that are the same in every language, but for the words that `create` fills in.
const FILES: [(&str, &str); 8] = [
    (
        "scenes/main.bsn",
        include_str!("../../../examples/runner/scenes/main.bsn"),
    ),
    (
        "scenes/coin.bsn",
        include_str!("../../../examples/runner/scenes/coin.bsn"),
    ),
    (INPUT, include_str!("../../../examples/runner/input.json")),
    (
        "playtest.jsonl",
        include_str!("../../../examples/runner/playtest.jsonl"),
    ),
    // Under other names, as they are not meant for this repository.
    ("AGENTS.md", include_str!("../template/agents.md")),
    ("CLAUDE.md", include_str!("../template/claude.md")),
    ("README.md", include_str!("../template/readme.md")),
    (".gitignore", include_str!("../template/gitignore")),
];

/// Only the engine knows its components, so it writes these itself. The actions in them are those of `INPUT`.
const TYPINGS: [&str; 2] = ["locus.d.ts", "tsconfig.json"];

fn failed(engine: &Path, kind: ErrorKind, why: String) -> io::Error {
    let engine = engine.display();
    let text = format!(
        "{engine} {why}. Build it with `cargo build -p locus-engine`, or set LOCUS_ENGINE to its path."
    );
    io::Error::new(kind, text)
}

/// Has the engine do something with a project that only it can.
fn ask(
    engine: &Path,
    project: &Path,
    arguments: &[&str],
    said: fn() -> Stdio,
) -> io::Result<Output> {
    // A path is meant from here, not from the project; a bare name is looked up in PATH.
    let program = match engine.components().count() {
        1 => engine.into(),
        _ => absolute(engine)?,
    };
    Command::new(program)
        .args(arguments)
        .current_dir(project)
        .stdin(Stdio::null())
        .stdout(said())
        .stderr(said())
        .output()
        .map_err(|error| failed(engine, error.kind(), format!("can't be run: {error}")))
}

/// Has the engine write `locus.d.ts` into a project, and a `tsconfig.json` if it has none.
pub fn write_typings(engine: &Path, project: &Path) -> io::Result<()> {
    let output = ask(engine, project, &["--types"], Stdio::piped)?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last = said.lines().last().unwrap_or_default();
    let why = format!(
        "ended with {}, and not with locus.d.ts, the typings of its components: {last}",
        output.status
    );
    Err(failed(engine, ErrorKind::Other, why))
}

/// Has the engine cook a project's models, for a target or for this system. It says itself what it does; whether all went
/// well.
pub fn cook(engine: &Path, project: &Path, target: Option<&str>) -> io::Result<bool> {
    let arguments: Vec<&str> = ["--cook"].into_iter().chain(target).collect();
    Ok(ask(engine, project, &arguments, Stdio::inherit)?
        .status
        .success())
}

/// Makes a project in a directory that is empty or not there yet. `engine` is the `locus-engine` program.
pub fn create(project: &Path, language: &Language, engine: &Path) -> io::Result<()> {
    match fs::read_dir(project).map(|mut files| files.next().is_some()) {
        Ok(true) => {
            let why = format!("{} is not empty", project.display());
            return Err(io::Error::new(ErrorKind::AlreadyExists, why));
        }
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    // Elsewhere and first, so that without an engine nothing is left half made.
    let typings = tempfile::tempdir()?;
    let input = FILES.iter().find(|(file, _)| *file == INPUT);
    fs::write(typings.path().join(INPUT), input.expect("a row").1)?;
    write_typings(engine, typings.path())?;

    let project = absolute(project)?;
    let name = project.file_name().unwrap_or(project.as_os_str());
    let scripts = (language.scripts).map(|(name, _)| {
        (
            format!("{name}.ts"),
            format!("{name}.{}", language.extension),
        )
    });
    let name = name.to_string_lossy();
    // The guide first, as it has words to fill in too.
    let mut words = vec![("{guide}", language.guide.trim_end()), ("{name}", &name)];
    words.extend(scripts.iter().map(|(from, to)| (&**from, &**to)));
    for directory in DIRECTORIES {
        fs::create_dir_all(project.join(directory))?;
    }
    let put = |file: &str, text: &str| {
        // Never over a file that someone else has made meanwhile.
        File::create_new(project.join(file))?.write_all(text.as_bytes())
    };
    for (file, text) in FILES {
        let fill = |text: String, (word, with): &(&str, &str)| text.replace(word, with);
        put(file, &words.iter().fold(text.to_owned(), fill))?;
    }
    for (name, text) in language.scripts {
        put(&format!("scripts/{name}.{}", language.extension), text)?;
    }
    for file in TYPINGS {
        put(file, &fs::read_to_string(typings.path().join(file))?)?;
    }
    // What is in it is from here.
    trust::Trusted::own().allow(&project)?;
    Ok(())
}
