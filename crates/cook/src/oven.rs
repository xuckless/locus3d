//! Cooks the models of a project into its kitchen.

use std::fs;
use std::io;
use std::path::Path;

use crate::still::Still;
use crate::{Did, Format, Report, Source, files, glb, keep, kitchen};

/// Cooks one model, by its path in the project, unless that is done already. It uses the threads of the pool it is called in.
pub fn cook(project: &Path, file: &str, format: Format) -> Report {
    let did = try_cook(project, file, format);
    Report {
        file: file.into(),
        did: did.unwrap_or_else(|error| Did::Failed { error }),
    }
}

/// What does not move of a model from far away, by its path in the project and the number of one of its scenes.
pub fn still(project: &Path, file: &str, scene: usize) -> Result<Option<Still>, String> {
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
