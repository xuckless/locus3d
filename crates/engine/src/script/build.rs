//! Turns a script's source into something a host can start. Runs on a thread of its own, because the Rust compiler takes
//! seconds.

use std::fs;
use std::io;
use std::path::Path;
use std::process::{self, Command};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};

use locus_protocol::ScriptError;
use swc_common::errors::{DiagnosticBuilder, Emitter, Handler};
use swc_common::sync::Lrc;
use swc_common::{BytePos, SourceMap};
use swc_ts_fast_strip::{Options, operate};
use wasmtime::component::Component;
use wit_component::ComponentEncoder;

use super::Program;
use super::js::JsProgram;
use super::wasm::{Wasm, WasmProgram};

/// Where Rust scripts are compiled, in the project.
const RUST: &str = ".locus/rust";
/// For which target.
const WASM: &str = "wasm32-unknown-unknown";

/// A compiled script, ready to start as often as needed.
pub enum Artifact {
    JavaScript(String),
    Component(Component),
}

type Build = fn(&Path, &str, String, &wasmtime::Engine) -> Result<Artifact, ScriptError>;

/// The languages, by file extension.
pub const LANGUAGES: [(&str, Build); 3] = [
    ("ts", |_, _, source, _| strip_types(source)),
    ("js", |_, _, source, _| strip_types(source)),
    ("rs", |project, file, _, engine| {
        build_rust(project, file, engine)
    }),
];

impl Artifact {
    pub fn start(
        &self,
        project: &Path,
        file: &str,
        wasm: &Wasm,
    ) -> Result<Box<dyn Program>, ScriptError> {
        Ok(match self {
            Self::JavaScript(source) => Box::new(JsProgram::start(file, source)?),
            Self::Component(component) => {
                Box::new(WasmProgram::start(&project.join(file), component, wasm)?)
            }
        })
    }
}

pub fn unplaced(text: impl ToString) -> ScriptError {
    ScriptError {
        line: None,
        column: None,
        text: text.to_string(),
    }
}

/// Blanks out the types in place, so that errors keep their line and column without a source map.
fn strip_types(source: String) -> Result<Artifact, ScriptError> {
    struct Found(Sender<(Option<BytePos>, String)>);
    impl Emitter for Found {
        fn emit(&mut self, found: &mut DiagnosticBuilder<'_>) {
            let start = found.span.primary_span().map(|span| span.lo);
            // Only the first is asked for.
            let _ = self.0.send((start, found.message()));
        }
    }
    let (found, errors) = channel();
    let map = Lrc::new(SourceMap::default());
    let handler = Handler::with_emitter(false, false, Box::new(Found(found)));
    let options = Options {
        module: Some(true),
        ..Options::default()
    };
    match operate(&map, &handler, source, options) {
        Ok(output) => Ok(Artifact::JavaScript(output.code)),
        Err(error) => {
            let (start, text) = errors.try_recv().unwrap_or((None, error.message));
            let place = start.map(|start| map.lookup_char_pos(start));
            Err(ScriptError {
                line: place.as_ref().map(|place| place.line as u32),
                column: place.as_ref().map(|place| place.col.0 as u32 + 1),
                text,
            })
        }
    }
}

/// Leaves a file alone that is right already, or cargo would build all that depends on it again. Another engine in the
/// same project never sees half of one.
fn put(path: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|now| now == text) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().expect("a file in a directory"))?;
    let beside = path.with_extension(process::id().to_string());
    fs::write(&beside, text)?;
    fs::rename(beside, path)
}

/// The package that is made for a Rust script.
fn package_of(file: &str) -> String {
    let name = (file.trim_end_matches(".rs").chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' });
    format!("script_{}", name.collect::<String>())
}

/// What was compiled for a system without a compiler, by `compile_all` on another.
fn compiled(project: &Path, file: &str) -> Result<Vec<u8>, ScriptError> {
    let module = format!("{RUST}/target/{WASM}/release/{}.wasm", package_of(file));
    fs::read(project.join(&module)).map_err(|error| {
        unplaced(format!(
            "it was not compiled when the project was packed: {module}: {error}"
        ))
    })
}

/// Compiles the project's Rust scripts for a system without a compiler. Gives those that can't be.
pub fn compile_all(project: &Path) -> io::Result<Vec<(String, ScriptError)>> {
    let mut failed = Vec::new();
    for path in locus_cook::files(&project.join("scripts"), &["rs"])? {
        // Another may only be a part of one.
        if !fs::read_to_string(&path)?.contains("script!(") {
            continue;
        }
        let file = path.strip_prefix(project).expect("it is in there");
        let file = file.to_string_lossy();
        if let Err(error) = compile(project, &file) {
            failed.push((file.into_owned(), error));
        }
    }
    Ok(failed)
}

fn build_rust(
    project: &Path,
    file: &str,
    engine: &wasmtime::Engine,
) -> Result<Artifact, ScriptError> {
    let module = match cfg!(target_os = "android") {
        true => compiled(project, file)?,
        false => compile(project, file)?,
    };
    let component = ComponentEncoder::default()
        .validate(true)
        .module(&module)
        .and_then(|encoder| encoder.encode());
    let component = component.map_err(|error| unplaced(format!("{error:#}")))?;
    let component =
        Component::new(engine, component).map_err(|error| unplaced(format!("{error:#}")))?;
    Ok(Artifact::Component(component))
}

/// Compiles one `.rs` file to WebAssembly against `sdk.rs`, in a package made for it under the project's `.locus`.
fn compile(project: &Path, file: &str) -> Result<Vec<u8>, ScriptError> {
    /// Cargo builds one after the other in one target directory anyway, and nobody may see half a file.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let path = project.join(file);
    let place = project.join(RUST);
    let name = package_of(file);
    let package = place.join(&name);
    // Debug lines are what turn a trap into a file and line.
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [lib]\ncrate-type = [\"cdylib\"]\npath = {path:?}\n\
         [dependencies]\nlocus-script = {{ path = \"../sdk\" }}\nserde = {{ version = \"1\", features = [\"derive\"] }}\n\
         [profile.release]\ndebug = \"line-tables-only\"\npanic = \"abort\"\n[workspace]\n",
    );
    let files = [
        (project.join(".locus/.gitignore"), "*\n"),
        (place.join("sdk/Cargo.toml"), include_str!("sdk.toml")),
        (place.join("sdk/lib.rs"), include_str!("sdk.rs")),
        (place.join("sdk/wit/script.wit"), include_str!("script.wit")),
        (package.join("Cargo.toml"), &manifest),
    ];
    for (path, text) in files {
        put(&path, text).map_err(|error| unplaced(format!("{}: {error}", path.display())))?;
    }

    let output = Command::new("cargo")
        .args(["build", "--release", "--target", WASM])
        .args(["--message-format=json", "--target-dir"])
        .arg(place.join("target"))
        .current_dir(&package)
        .output()
        .map_err(|error| {
            unplaced(format!(
                "a Rust script needs cargo, which can't be run: {error}"
            ))
        })?;
    let messages = || {
        let lines = output.stdout.split(|&byte| byte == b'\n');
        lines.filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
    };
    if !output.status.success() {
        let error = messages()
            .map(|message| message["message"].clone())
            .find(|message| message["level"] == "error");
        let Some(error) = error else {
            return Err(unplaced(String::from_utf8_lossy(&output.stderr)));
        };
        let mut spans = error["spans"].as_array().into_iter().flatten();
        let span = spans
            .find(|span| span["is_primary"] == true && span["file_name"].as_str() == path.to_str());
        let number = |field: &str| span.and_then(|span| Some(span[field].as_u64()? as u32));
        // An error outside the script keeps rustc's own text, which names the other file.
        let text = &error[if span.is_some() {
            "message"
        } else {
            "rendered"
        }];
        return Err(ScriptError {
            line: number("line_start"),
            column: number("column_start"),
            text: text.as_str().unwrap_or_default().into(),
        });
    }
    let module = messages()
        .filter_map(|message| message["filenames"][0].as_str().map(str::to_owned))
        .find(|file| file.ends_with(".wasm"))
        .ok_or_else(|| unplaced("cargo built no .wasm file"))?;
    fs::read(module).map_err(unplaced)
}
