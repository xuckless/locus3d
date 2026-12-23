//! Makes a new project: a directory with a scene, a script, a playtest and what an agent has to know. The scene, the
//! TypeScript script and the playtest are those of `examples/runner`; the rest is in `template`.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, absolute};
use std::process::{Command, Stdio};

/// What the first script is written in. A project can have scripts in both.
pub struct Language {
    extension: &'static str,
    player: &'static str,
    /// The part of `AGENTS.md` about scripts.
    guide: &'static str,
}

pub const TYPESCRIPT: Language = Language {
    extension: "ts",
    player: include_str!("../../../examples/runner/scripts/player.ts"),
    guide: include_str!("../template/typescript.md"),
};
pub const RUST: Language = Language {
    extension: "rs",
    player: include_str!("../template/player.rs"),
    guide: include_str!("../template/rust.md"),
};

/// Directories that a project has even while they are empty.
const DIRECTORIES: [&str; 3] = ["assets", "scenes", "scripts"];

/// The files that are the same in every language, but for the words that `create` fills in.
const FILES: [(&str, &str); 6] = [
    (
        "scenes/main.bsn",
        include_str!("../../../examples/runner/scenes/main.bsn"),
    ),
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

/// Only the engine knows its components, so it writes these itself.
const TYPINGS: [&str; 2] = ["locus.d.ts", "tsconfig.json"];

/// Has the engine write `locus.d.ts` into a project, and a `tsconfig.json` if it has none.
pub fn write_typings(engine: &Path, project: &Path) -> io::Result<()> {
    let failed = |kind, why: String| {
        let engine = engine.display();
        let text = format!(
            "{engine} {why}. It has to write locus.d.ts, the typings of its components. \
             Build it with `cargo build -p locus-engine`, or set LOCUS_ENGINE to its path."
        );
        io::Error::new(kind, text)
    };
    // A path is meant from here, not from the project; a bare name is looked up in PATH.
    let program = match engine.components().count() {
        1 => engine.into(),
        _ => absolute(engine)?,
    };
    let output = Command::new(program)
        .arg("--types")
        .current_dir(project)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| failed(error.kind(), format!("can't be run: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last = said.lines().last().unwrap_or_default();
    Err(failed(
        ErrorKind::Other,
        format!("ended with {}: {last}", output.status),
    ))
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
    write_typings(engine, typings.path())?;

    let project = absolute(project)?;
    let name = project.file_name().unwrap_or(project.as_os_str());
    let script = format!("scripts/player.{}", language.extension);
    // The guide first, as it has words to fill in too.
    let words = [
        ("{guide}", language.guide.trim_end()),
        ("scripts/player.ts", &script),
        ("{name}", &name.to_string_lossy()),
    ];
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
    put(&script, language.player)?;
    for file in TYPINGS {
        put(file, &fs::read_to_string(typings.path().join(file))?)?;
    }
    Ok(())
}
