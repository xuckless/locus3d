//! Makes the files of a finished game out of a project: all that it may read, cooked and compiled for one system, under the
//! names that it has in the project, so that scenes and scripts find it.
//!
//! What was cooked takes the place of a model. A picture that only materials use becomes a black one that says which it was
//! (`locus_cook::stub`), as those that were cooked of it are beside the project's others.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use bevy::gltf::gltf;
use bevy::prelude::World;
use locus_cook::{Did, Report, Source, Target, still};
use locus_project::DLSS;

use crate::model::{ASSETS, is_gltf};
use crate::player::{self, Game};
use crate::script::LANGUAGES;
use crate::{material, script, terrain};

/// Directories that nothing in a game reads, beside those whose names begin with a dot.
const NO_DIRECTORIES: [&str; 3] = ["node_modules", "target", "saves"];
/// Nor these files, by how their names end.
const NO_FILES: [&str; 8] = [
    ".d.ts",
    "tsconfig.json",
    "package.json",
    "package-lock.json",
    "input.user.json",
    ".md",
    ".jsonl",
    ".blend",
];

/// Cooks what changed in a project.
pub fn cook(
    world: &World,
    project: &Path,
    target: &Target,
    tell: &mut dyn FnMut(Report),
) -> Result<(), String> {
    material::cook_all(project, target.format, &mut *tell);
    locus_cook::cook_all(project, target.format, &mut *tell).map_err(|error| error.to_string())?;
    // Scenes are read by the components that an engine knows.
    terrain::cook_all(world, project, target.format, tell).map_err(|error| error.to_string())
}

/// The files below a directory that a game may read, by their paths in the project.
fn files(project: &Path, directory: &str, found: &mut Vec<String>) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{directory:?}: {error}");
    for entry in fs::read_dir(project.join(directory)).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = (entry.file_name().into_string())
            .map_err(|name| format!("{directory:?} has {name:?}, which is not in Unicode"))?;
        let path = format!("{directory}{name}");
        let is_directory = entry.path().is_dir();
        // Not even by accident, as it is nobody's to pass on like this.
        let is_nvidias = DLSS.iter().any(|start| name.starts_with(start));
        if name.starts_with('.') || is_nvidias {
            continue;
        }
        if is_directory && !NO_DIRECTORIES.contains(&&*name) {
            files(project, &(path + "/"), found)?;
        } else if !is_directory && !NO_FILES.iter().any(|end| name.ends_with(end)) {
            found.push(path);
        }
    }
    Ok(())
}

fn read(project: &Path, file: &str) -> Result<Vec<u8>, String> {
    fs::read(project.join(file)).map_err(|error| format!("{file}: {error}"))
}

fn write(place: &Path, file: &str, bytes: &[u8]) -> Result<(), String> {
    let path = place.join(file);
    (fs::create_dir_all(path.parent().expect("it is in one"))
        .and_then(|()| fs::write(&path, bytes)))
    .map_err(|error| format!("{}: {error}", path.display()))
}

/// Writes what a model's scenes are from far away, for cells that are not there and for forests.
fn stand(project: &Path, file: &str, place: &Path) -> Result<(), String> {
    let gltf = gltf::Gltf::open(project.join(file)).map_err(|error| error.to_string())?;
    (0..gltf.scenes().len()).try_for_each(|scene| {
        let still = locus_cook::still(project, file, scene)?;
        still::pack(place, file, scene, still.as_ref())
    })
}

/// Writes the files of the game into a directory. The project was cooked before. `system` is the target of Rust that its
/// program was built for.
pub fn pack(
    project: &Path,
    game: &Game,
    target: &Target,
    system: &str,
    place: &Path,
) -> Result<(), String> {
    let mut all = Vec::new();
    files(project, "", &mut all)?;
    all.sort();
    if !all.contains(&game.scene) {
        return Err(format!("the project has no scene {:?}", game.scene));
    }

    // Needed only for what is cooked, unless something else names them too.
    let mut sources: BTreeSet<String> = (material::sources(project).into_iter())
        .map(|file| format!("{ASSETS}{file}"))
        .collect();
    let mut texts = String::new();
    for file in &all {
        let bytes = read(project, file)?;
        if is_gltf(file) {
            sources.extend(
                locus_cook::beside(file, &bytes).map_err(|error| format!("{file}: {error}"))?,
            );
        } else if !file.ends_with(material::ENDING)
            && let Ok(text) = String::from_utf8(bytes)
        {
            texts += &text;
        }
    }
    let is_seen_afar = ["Cells", "Scatter"].iter().any(|name| texts.contains(name));
    sources.retain(|file| !texts.contains(file.strip_prefix(ASSETS).unwrap_or(file)));

    for file in &all {
        let bytes = read(project, file)?;
        let failed = |error: String| format!("{file}: {error}");
        let extension = file.rsplit('.').next().unwrap_or_default();
        let bytes = if is_gltf(file) {
            if is_seen_afar {
                stand(project, file, place).map_err(failed)?;
            }
            let source = Source::open(project, file, &bytes).map_err(failed)?;
            let cooked = source.cooked(project, target.format);
            fs::read(cooked).map_err(|error| failed(format!("it is not cooked: {error}")))?
        } else if LANGUAGES.iter().any(|(language, _)| *language == extension) {
            let packed = script::pack(project, file, system);
            match packed.map_err(|error| script::placed(file, &error))? {
                Some(bytes) => bytes,
                None => continue,
            }
        } else if sources.contains(file) {
            match locus_cook::stub(&bytes) {
                Ok(stub) => stub,
                // The numbers of a model.
                Err(_) => continue,
            }
        } else {
            bytes
        };
        write(place, file, &bytes)?;
    }
    let kitchen = locus_cook::kitchen(project, target.format);
    for path in locus_cook::files(&kitchen, &["ktx2"]).map_err(|error| error.to_string())? {
        let file = path.strip_prefix(project).expect("it is in there");
        let file = file.to_str().ok_or("a name is not in Unicode")?;
        write(place, file, &read(project, file)?)?;
    }
    let game = serde_json::to_vec_pretty(game).expect("plain data");
    write(place, player::FILE, &game)
}

/// Whether a report is of a failure.
pub fn is_failure(report: &Report) -> bool {
    matches!(report.did, Did::Failed { .. })
}
