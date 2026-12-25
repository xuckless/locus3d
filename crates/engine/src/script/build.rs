//! Turns a script's source into something a host can start. Runs on a thread of its own, because the Rust compiler takes
//! seconds. A finished game has scripts that are compiled already (`pack`), under the names of their sources.

use std::path::Path;

use locus_protocol::ScriptError;
use wasmtime::component::Component;

#[cfg(feature = "tools")]
use super::compile;
use super::js::JsProgram;
use super::wasm::{self, Wasm, WasmProgram};
use super::{Failure, Program, Sources};

/// A compiled script, ready to start as often as needed.
pub enum Artifact {
    JavaScript(String),
    Component(Component),
}

type Build = fn(&Path, &str, Vec<u8>, &wasmtime::Engine) -> Result<Artifact, ScriptError>;

/// The languages, by file extension.
pub const LANGUAGES: [(&str, Build); 3] = [
    ("ts", |_, _, source, _| build_js(source)),
    ("js", |_, _, source, _| build_js(source)),
    ("rs", build_rust),
];

impl Artifact {
    pub(super) fn start(
        &self,
        project: &Path,
        file: &str,
        wasm: &Wasm,
        sources: &mut Sources,
    ) -> Result<Box<dyn Program>, Failure> {
        Ok(match self {
            Self::JavaScript(source) => Box::new(JsProgram::start(project, file, source, sources)?),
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

pub fn text_of(source: Vec<u8>) -> Result<String, ScriptError> {
    String::from_utf8(source).map_err(unplaced)
}

pub fn build_js(source: Vec<u8>) -> Result<Artifact, ScriptError> {
    let source = text_of(source)?;
    #[cfg(feature = "tools")]
    let source = compile::strip_types(source)?;
    Ok(Artifact::JavaScript(source))
}

fn build_rust(
    project: &Path,
    file: &str,
    source: Vec<u8>,
    engine: &wasmtime::Engine,
) -> Result<Artifact, ScriptError> {
    let component = match wasm::is_compiled(&source) {
        true => wasm::open(engine, &source),
        #[cfg(feature = "tools")]
        false => Component::new(engine, compile::component(project, file)?),
        #[cfg(not(feature = "tools"))]
        false => {
            return Err(unplaced(format!(
                "{file} was not compiled when {} was packed",
                project.display()
            )));
        }
    };
    let component = component.map_err(|error| unplaced(format!("{error:#}")))?;
    Ok(Artifact::Component(component))
}
