//! Turns a script's source into something a host can start. Runs on a worker thread, because the
//! Rust compiler takes seconds.

use crate::{
    js::JsProgram,
    plugin::{Engines, Program},
    report::{At, ScriptError, Stage},
    wasm::WasmProgram,
};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::mpsc::{Sender, channel},
};
use swc_common::{
    SourceMap,
    errors::{DiagnosticBuilder, Emitter, Handler},
    sync::Lrc,
};
use swc_ts_fast_strip::{Options, operate};
use wasmtime::component::Component;
use wit_component::ComponentEncoder;

/// A compiled script, ready to start on the main thread.
pub enum Artifact {
    JavaScript(String),
    Component(Component),
}

impl Artifact {
    pub fn start(self, path: &Path, engines: &Engines) -> Result<Box<dyn Program>, ScriptError> {
        Ok(match self {
            Self::JavaScript(source) => Box::new(JsProgram::start(path, &source, &engines.js)?),
            Self::Component(component) => {
                Box::new(WasmProgram::start(path, &component, &engines.wasm)?)
            }
        })
    }
}

pub fn fail(script: &Path, stage: Stage, at: At, message: impl Into<String>) -> ScriptError {
    ScriptError {
        script: script.to_owned(),
        stage,
        at,
        message: message.into(),
    }
}

/// Builds by file extension.
pub fn build(
    path: &Path,
    source: String,
    engine: &wasmtime::Engine,
) -> Result<Artifact, ScriptError> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("ts" | "js") => strip_types(path, source).map(Artifact::JavaScript),
        Some("rs") => compile_rust(path, engine).map(Artifact::Component),
        _ => Err(fail(
            path,
            Stage::Compile,
            At::Unknown,
            "scripts are .ts, .js or .rs files",
        )),
    }
}

/// Blanks out the types in place, so runtime errors keep their source line without a source map.
fn strip_types(path: &Path, source: String) -> Result<String, ScriptError> {
    struct Found(Sender<(Option<swc_common::BytePos>, String)>);
    impl Emitter for Found {
        fn emit(&mut self, found: &mut DiagnosticBuilder<'_>) {
            let start = found.span.primary_span().map(|span| span.lo);
            self.0.send((start, found.message())).ok();
        }
    }
    let (found, errors) = channel();
    let map = Lrc::new(SourceMap::default());
    let handler = Handler::with_emitter(false, false, Box::new(Found(found)));
    let options = Options {
        module: Some(true),
        ..Options::default()
    };
    operate(&map, &handler, source, options)
        .map(|output| output.code)
        .map_err(|error| {
            let (start, message) = errors.try_recv().unwrap_or((None, error.message));
            let at = start.map_or(At::Unknown, |start| {
                let found = map.lookup_char_pos(start);
                At::Line {
                    line: found.line as u32,
                    column: Some(found.col.0 as u32 + 1),
                }
            });
            fail(path, Stage::Compile, at, message)
        })
}

/// Compiles one `.rs` file against `script-sdk`, in a generated package under `target/scripts`.
fn compile_rust(path: &Path, engine: &wasmtime::Engine) -> Result<Component, ScriptError> {
    let unplaced = |error: String| fail(path, Stage::Compile, At::Unknown, error);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("host sits in the workspace");
    let packages = root.join("target/scripts");
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("script");
    let package = packages.join(name);
    // Debug lines are what turn a trap into a file and line.
    let manifest = format!(
        "[package]\nname = {name:?}\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [lib]\ncrate-type = [\"cdylib\"]\npath = {path:?}\n\
         [dependencies]\nscript-sdk = {{ path = {:?} }}\n\
         [profile.release]\ndebug = \"line-tables-only\"\npanic = \"abort\"\n[workspace]\n",
        root.join("script-sdk"),
    );
    fs::create_dir_all(&package)
        .and_then(|()| fs::write(package.join("Cargo.toml"), manifest))
        .map_err(|error| unplaced(error.to_string()))?;

    let output = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--target=wasm32-unknown-unknown",
            "--message-format=json",
        ])
        .arg("--target-dir")
        .arg(packages.join("target"))
        .current_dir(&package)
        .output()
        .map_err(|error| unplaced(format!("cannot run cargo: {error}")))?;
    let messages = || {
        let lines = output.stdout.split(|&byte| byte == b'\n');
        lines.filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
    };
    if !output.status.success() {
        let error = messages()
            .map(|m| m["message"].clone())
            .find(|m| m["level"] == "error");
        let Some(error) = error else {
            return Err(unplaced(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        };
        let here = |s: &&serde_json::Value| {
            s["is_primary"] == true && s["file_name"].as_str() == path.to_str()
        };
        let span = error["spans"]
            .as_array()
            .and_then(|spans| spans.iter().find(here));
        let number = |field: &str| span.and_then(|s| s[field].as_u64()).map(|n| n as u32);
        let at = number("line_start").map(|line| At::Line {
            line,
            column: number("column_start"),
        });
        // An error outside the script keeps rustc's own text, which names the other file.
        let field = if at.is_some() { "message" } else { "rendered" };
        let text = error[field].as_str().unwrap_or_default();
        return Err(fail(path, Stage::Compile, at.unwrap_or(At::Unknown), text));
    }
    let module = messages()
        .filter_map(|m| m["filenames"][0].as_str().map(str::to_owned))
        .find(|file| file.ends_with(".wasm"))
        .ok_or_else(|| unplaced("cargo built no .wasm file".to_owned()))?;
    let module = fs::read(module).map_err(|error| unplaced(error.to_string()))?;
    ComponentEncoder::default()
        .validate(true)
        .module(&module)
        .and_then(|encoder| encoder.encode())
        .map_err(|error| unplaced(format!("{error:#}")))
        .and_then(|bytes| {
            Component::new(engine, bytes).map_err(|error| unplaced(format!("{error:#}")))
        })
}
