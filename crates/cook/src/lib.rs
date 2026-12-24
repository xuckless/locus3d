//! The cooker: turns a project's glTF files into ones that the GPU takes as they are, with their tangents worked out, their
//! textures compressed and their meshes ordered. What it makes is a cache in the project's `.locus`, which may be deleted at
//! any time: the source stays the truth.

pub mod far;
mod glb;
mod hidden;
mod mesh;
mod source;
mod texture;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

pub use source::{Source, beside};
pub use texture::{Format, Role, cook as cook_picture};

/// To be raised with every change to what comes out for the same source.
pub const VERSION: u32 = 6;

/// What a game is cooked for.
pub struct Target {
    pub name: &'static str,
    pub format: Format,
}

pub const TARGETS: [Target; 3] = [
    Target {
        name: "linux",
        format: Format::Bc7,
    },
    Target {
        name: "windows",
        format: Format::Bc7,
    },
    Target {
        name: "android",
        format: Format::Astc,
    },
];

/// What became of a model, as `locus cook` tells it.
#[derive(Serialize, Debug, PartialEq)]
pub struct Report {
    /// Its path in the project.
    pub file: String,
    #[serde(flatten)]
    pub did: Did,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "did", rename_all = "lowercase")]
pub enum Did {
    // `cooked` is where the result is, in the project.
    /// Nothing: it has not changed since it was cooked.
    Fresh {
        cooked: PathBuf,
    },
    Cooked {
        cooked: PathBuf,
        textures: usize,
        meshes: usize,
        bytes: usize,
    },
    Failed {
        error: String,
    },
}

/// Where the project keeps what is cooked in one format.
pub fn kitchen(project: &Path, format: Format) -> PathBuf {
    project.join(".locus/cooked").join(format.recipe().name)
}

/// Cooks one model, by its path in the project, unless that is done already. It uses the threads of the pool it is called in.
pub fn cook(project: &Path, file: &str, format: Format) -> Report {
    let did = try_cook(project, file, format);
    Report {
        file: file.into(),
        did: did.unwrap_or_else(|error| Did::Failed { error }),
    }
}

/// What does not move of a model from far away, by its path in the project and the number of one of its scenes.
pub fn still(project: &Path, file: &str, scene: usize) -> Result<Option<far::Still>, String> {
    let bytes = fs::read(project.join(file)).map_err(|error| error.to_string())?;
    glb::still(&Source::open(project, file, &bytes)?, scene)
}

fn try_cook(project: &Path, file: &str, format: Format) -> Result<Did, String> {
    let bytes = fs::read(project.join(file)).map_err(|error| error.to_string())?;
    let source = Source::open(project, file, &bytes)?;
    let cooked = source.cooked(project, format);
    let name = cooked
        .strip_prefix(project)
        .expect("it is in there")
        .to_owned();
    if cooked.exists() {
        return Ok(Did::Fresh { cooked: name });
    }
    let made = glb::cook(&source, format)?;
    keep(&cooked, &made.bytes)?;
    // What was made of the file's earlier versions.
    let directory = cooked.parent().expect("it is in one");
    for old in files(directory, &["glb"]).map_err(|error| error.to_string())? {
        if old != cooked {
            // Someone else may have, or be reading it.
            let _ = fs::remove_file(old);
        }
    }
    Ok(Did::Cooked {
        cooked: name,
        textures: made.textures,
        meshes: made.meshes,
        bytes: made.bytes.len(),
    })
}

/// Puts what is cooked in its place: whole or not at all, as an engine may be about to read it.
pub fn keep(place: &Path, bytes: &[u8]) -> Result<(), String> {
    let write = || {
        let directory = place.parent().expect("it is in one");
        fs::create_dir_all(directory)?;
        let mut new = tempfile::Builder::new()
            .suffix(".new")
            .tempfile_in(directory)?;
        new.write_all(bytes)?;
        new.persist(place).map_err(|error| error.error)
    };
    let kept: io::Result<fs::File> = write();
    kept.map_err(|error| format!("{}: {error}", place.display()))?;
    Ok(())
}

/// Cooks every model in the project's `assets`, tells of each, and forgets those that are gone.
pub fn cook_all(project: &Path, format: Format, mut tell: impl FnMut(Report)) -> io::Result<()> {
    for path in files(&project.join("assets"), &["glb", "gltf"])? {
        let name = path.strip_prefix(project).expect("it is in there");
        tell(match name.to_str() {
            Some(name) => cook(project, name, format),
            None => Report {
                file: name.display().to_string(),
                did: Did::Failed {
                    error: "its path is not in Unicode".into(),
                },
            },
        });
    }
    let kitchen = kitchen(project, format);
    for cooked in files(&kitchen, &["glb", "ktx2"])? {
        // Named after the source, with a file for each of its versions, or the pictures of a material, in it.
        let of = cooked.parent().expect("it is in one");
        let source = of.strip_prefix(&kitchen).expect("it is in there");
        if !project.join(source).exists() {
            match fs::remove_dir_all(of) {
                // With the one before.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                other => other?,
            }
        }
    }
    Ok(())
}

/// The files with one of these extensions in a directory, if it is there, and those below it, in the order of their names.
pub fn files(directory: &Path, extensions: &[&str]) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut left: Vec<PathBuf> = directory
        .exists()
        .then(|| directory.to_owned())
        .into_iter()
        .collect();
    while let Some(directory) = left.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                left.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extensions.iter().any(|one| extension == *one))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}
