//! A glTF file as it is on the disk, with the files beside it, and the name of what is cooked from it.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gltf::Glb;
use serde_json::Value;

#[cfg(feature = "cook")]
use crate::{Format, VERSION, kitchen};

pub struct Source<'a> {
    file: String,
    /// All of it, as it was read.
    pub bytes: &'a [u8],
    pub json: Value,
    /// The binary part of a .glb.
    pub blob: Cow<'a, [u8]>,
    /// What it takes from other files, by the names it has for them.
    beside: BTreeMap<String, Vec<u8>>,
}

const MAGIC: &[u8] = b"glTF";

fn parts(bytes: &[u8]) -> Result<(Value, Cow<'_, [u8]>), String> {
    let (json, blob) = match bytes.starts_with(MAGIC) {
        true => {
            let glb = Glb::from_slice(bytes).map_err(|error| error.to_string())?;
            (glb.json, glb.bin.unwrap_or_default())
        }
        false => (bytes.into(), Cow::default()),
    };
    let json = serde_json::from_slice(&json).map_err(|error| error.to_string())?;
    Ok((json, blob))
}

/// The files that a glTF file needs beside it: its own name for each, and the path from where the file itself is.
fn names(json: &Value) -> impl Iterator<Item = (&str, String)> {
    let parts = ["buffers", "images"].map(|kind| json[kind].as_array());
    (parts.into_iter().flatten().flatten())
        .filter_map(|part| part["uri"].as_str())
        .filter(|uri| !uri.starts_with("data:"))
        .map(|uri| {
            let path = urlencoding::decode(uri).map_or(uri.into(), Cow::into_owned);
            (uri, path)
        })
}

/// Where a file's name for another one leads. Never out of the project: models come from strangers, and what they name is
/// read, and copied into what is cooked.
fn from(file: &str, path: &str) -> Result<String, String> {
    let outside = || format!("it needs {path:?}, which is not in the project");
    if path.starts_with('/') || path.contains(['\\', ':']) {
        return Err(outside());
    }
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop().ok_or_else(outside)?),
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

/// The files that a glTF file, by its path in the project, needs beside it.
pub fn beside(file: &str, bytes: &[u8]) -> Result<Vec<String>, String> {
    let (json, _) = parts(bytes)?;
    names(&json).map(|(_, path)| from(file, &path)).collect()
}

impl<'a> Source<'a> {
    /// `bytes` are what the file, by its path in the project, holds.
    pub fn open(project: &Path, file: &str, bytes: &'a [u8]) -> Result<Self, String> {
        let (json, blob) = parts(bytes)?;
        let mut beside = BTreeMap::new();
        for (uri, path) in names(&json) {
            let path = from(file, &path)?;
            let read = fs::read(project.join(&path)).map_err(|error| format!("{path}: {error}"))?;
            beside.insert(uri.to_owned(), read);
        }
        Ok(Self {
            file: file.into(),
            bytes,
            json,
            blob,
            beside,
        })
    }

    /// Where what is cooked from exactly this is, or will be.
    #[cfg(feature = "cook")]
    pub fn cooked(&self, project: &Path, format: Format) -> PathBuf {
        let mut hash = blake3::Hasher::new();
        let settings = format!("{VERSION} {:?}", format.recipe());
        let beside = (self.beside.iter()).flat_map(|(uri, bytes)| [uri.as_bytes(), bytes]);
        for part in [settings.as_bytes(), self.bytes].into_iter().chain(beside) {
            hash.update(&part.len().to_le_bytes());
            hash.update(part);
        }
        (kitchen(project, format).join(&self.file))
            .join(&hash.finalize().to_hex()[..32])
            .with_extension("glb")
    }

    /// What a `uri` in the file stands for.
    pub fn uri(&self, uri: &str) -> Result<Cow<'_, [u8]>, String> {
        if let Some(bytes) = self.beside.get(uri) {
            return Ok(bytes.into());
        }
        let data = uri.split_once(";base64,");
        let data = data.and_then(|(_, data)| STANDARD.decode(data).ok());
        Ok(data.ok_or("it holds data that is not in base64")?.into())
    }
}
