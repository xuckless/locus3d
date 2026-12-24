//! The cooker: turns a project's glTF files into ones that the GPU takes as they are, with their tangents worked out, their
//! textures compressed and their meshes ordered. What it makes is a cache in the project's `.locus`, which may be deleted at
//! any time: the source stays the truth.
//!
//! Without the feature `cook`, as in a finished game, it only knows how to find what was cooked.

// What only the cooker needs is left standing, rather than marked piece by piece.
#![cfg_attr(not(feature = "cook"), allow(dead_code, unused_imports))]

#[cfg(feature = "cook")]
mod far;
mod format;
#[cfg(feature = "cook")]
mod glb;
#[cfg(feature = "cook")]
mod hidden;
#[cfg(feature = "cook")]
mod mesh;
#[cfg(feature = "cook")]
mod oven;
mod source;
pub mod still;
mod stub;
#[cfg(feature = "cook")]
mod texture;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

pub use format::{Format, Role};
#[cfg(feature = "cook")]
pub use oven::{cook, cook_all, still};
pub use source::{Source, beside};
pub use stub::{content, mean, stub};
#[cfg(feature = "cook")]
pub use texture::cook as cook_picture;

#[cfg(not(feature = "cook"))]
pub fn cook_picture(_: image::RgbaImage, _: Role, _: Option<Format>) -> Result<Vec<u8>, String> {
    Err("the game was not packed with this picture for such a GPU".into())
}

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
    project.join(".locus/cooked").join(format.name())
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
