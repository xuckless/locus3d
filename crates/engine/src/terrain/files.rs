//! The pictures of terrains, as files that others change and as drafts that sculpting changes. A draft takes the place of its
//! file for every terrain that names it, until the scene is saved and it is the file. History holds squares of drafts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use bevy::prelude::*;
use locus_protocol::CommandError;
use rayon::prelude::*;
use serde_json::Value;

use super::{Lands, Terrain, field, renew, spread};
use crate::edit::Record;
use crate::scene::{file_error, write_whole};
use crate::script::Project;

/// Texels of a square to a side.
pub const SQUARE: u32 = 64;

/// What is in squares of drafts, by file and by the square's place in the picture, counted in squares. Each has rows
/// along X.
pub type Squares = BTreeMap<(String, [u32; 2]), Vec<f32>>;

/// A picture with numbers from 0 to 1.
#[derive(Clone)]
pub struct Raster {
    pub side: u32,
    /// Numbers of a texel: one is a height, four are weights.
    pub parts: usize,
    pub values: Vec<f32>,
}

impl Raster {
    pub fn at(&self, x: u32, z: u32) -> &[f32] {
        &self.values[(z * self.side + x) as usize * self.parts..][..self.parts]
    }

    /// Where the rows of a square are among the values.
    fn rows(&self, [x, z]: [u32; 2]) -> impl Iterator<Item = std::ops::Range<usize>> + use<> {
        let end = |at: u32| ((at + 1) * SQUARE).min(self.side) as usize;
        let (left, right, side, parts) = (
            (x * SQUARE) as usize,
            end(x),
            self.side as usize,
            self.parts,
        );
        ((z * SQUARE) as usize..end(z))
            .map(move |z| (z * side + left) * parts..(z * side + right) * parts)
    }

    pub fn square(&self, at: [u32; 2]) -> Vec<f32> {
        let rows = self.rows(at);
        rows.flat_map(|row| &self.values[row]).copied().collect()
    }

    /// Whether a square is of a picture like this.
    fn fits(&self, at: [u32; 2], new: &[f32]) -> bool {
        self.rows(at).map(|row| row.len()).sum::<usize>() == new.len()
    }

    fn put(&mut self, at: [u32; 2], new: &[f32]) {
        let mut new = new.iter();
        for row in self.rows(at) {
            for (value, new) in self.values[row].iter_mut().zip(&mut new) {
                *value = *new;
            }
        }
    }

    pub fn byte(value: f32) -> u8 {
        (value * 255.0).round() as u8
    }

    fn write(&self, name: &str) -> Result<Vec<u8>, String> {
        if self.parts == 1 {
            return field::write(name, self.side, &self.values);
        }
        let bytes = self.values.iter().copied().map(Self::byte).collect();
        let picture = image::RgbaImage::from_raw(self.side, self.side, bytes).expect("a square");
        let mut png = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        Ok(png)
    }
}

struct Draft {
    /// Shared with who reads it beside the game.
    raster: Arc<Raster>,
    /// It differs from its file.
    is_new: bool,
    /// How often it was changed.
    strokes: u64,
}

/// The drafts as they are at one moment, for another thread.
/// With how often each was changed.
pub type Drafts = BTreeMap<String, (u64, Arc<Raster>)>;

type Stamp = Option<(SystemTime, u64)>;

struct Known {
    stamp: Stamp,
    /// Grows when what terrains read of the file is another.
    version: u64,
}

#[derive(Resource, Default)]
pub struct Files {
    known: BTreeMap<String, Known>,
    drafts: BTreeMap<String, Draft>,
}

fn stamp(assets: &Path, file: &str) -> Stamp {
    let about = fs::metadata(assets.join(file)).ok()?;
    Some((about.modified().ok()?, about.len()))
}

impl Files {
    pub fn version(&mut self, assets: &Path, file: &str) -> u64 {
        let known = self.known.entry(file.into());
        let new = || Known {
            stamp: stamp(assets, file),
            version: 0,
        };
        known.or_insert_with(new).version
    }

    pub fn draft(&self, file: &str) -> Option<&Raster> {
        Some(&self.drafts.get(file)?.raster)
    }

    pub fn drafts(&self) -> Drafts {
        let all = self.drafts.iter();
        all.map(|(file, draft)| (file.clone(), (draft.strokes, draft.raster.clone())))
            .collect()
    }

    /// Differs whenever what is sculpted in a file does.
    pub fn strokes(&self, file: &str) -> Option<u64> {
        self.drafts.get(file).map(|draft| draft.strokes)
    }

    pub fn begin_draft(&mut self, file: &str, raster: Raster, is_new: bool) {
        let draft = Draft {
            raster: raster.into(),
            is_new,
            strokes: 0,
        };
        self.drafts.insert(file.into(), draft);
    }

    /// What of a scene was not saved is gone with it.
    pub fn forget(&mut self) {
        for (file, draft) in std::mem::take(&mut self.drafts) {
            if draft.is_new
                && let Some(known) = self.known.get_mut(&file)
            {
                known.version += 1;
            }
        }
    }
}

/// Shows the files that others changed. What was sculpted in them and not saved gives way.
pub fn watch(world: &mut World) {
    let assets = world.resource::<Project>().0.join("assets");
    let Files { known, drafts } = &mut *world.resource_mut::<Files>();
    let mut is_new = false;
    for (file, known) in known {
        let now = stamp(&assets, file);
        if now == known.stamp {
            continue;
        }
        known.stamp = now;
        known.version += 1;
        if drafts.remove(file).is_some_and(|draft| draft.is_new) {
            warn!(
                "{file} was changed by another program: what was sculpted in it since the last save is gone"
            );
        }
        is_new = true;
    }
    if !is_new {
        return;
    }
    let mut terrains = world.query_filtered::<Entity, With<Terrain>>();
    let all: Vec<Entity> = terrains.iter(world).collect();
    for entity in all {
        renew(world.entity_mut(entity));
    }
}

/// Puts squares into their drafts, as a stroke, undo and redo do.
pub fn put(world: &mut World, squares: &Squares) {
    if squares.is_empty() {
        return;
    }
    let drafts = &mut world.resource_mut::<Files>().drafts;
    let mut there = Vec::new();
    for ((file, at), values) in squares {
        let draft = drafts.get_mut(file);
        let draft = draft.filter(|draft| draft.raster.fits(*at, values));
        let Some(draft) = draft else {
            warn!("{file} was changed by another program since: that stays");
            continue;
        };
        Arc::make_mut(&mut draft.raster).put(*at, values);
        draft.is_new = true;
        draft.strokes += 1;
        there.push((file.as_str(), *at));
    }
    spread(world, &there);
}

/// Writes the drafts to their files, of those that the scene names.
pub fn save<'a>(
    world: &mut World,
    scene: impl Iterator<Item = &'a Record>,
) -> Result<(), CommandError> {
    let assets = world.resource::<Project>().0.join("assets");
    let terrains = scene.filter_map(|record| record.components.get("Terrain"));
    let named: BTreeSet<&str> = terrains
        .flat_map(|terrain| [&terrain["heights"], &terrain["weights"]])
        .filter_map(Value::as_str)
        .collect();
    world.resource_scope(|world, mut files: Mut<Files>| {
        let Files { known, drafts } = &mut *files;
        for (file, draft) in drafts.iter_mut().filter(|(_, draft)| draft.is_new) {
            let path = assets.join(file);
            // One made by a stroke that was undone.
            if !named.contains(&**file) && !path.exists() {
                continue;
            }
            let bytes = draft.raster.write(file);
            let bytes = bytes.map_err(|error| file_error(&path, error))?;
            fs::create_dir_all(path.parent().expect("it is below the project"))
                .and_then(|()| write_whole(&path, &bytes))
                .map_err(|error| file_error(&path, error))?;
            draft.is_new = false;
            if let Some(known) = known.get_mut(file) {
                known.stamp = stamp(&assets, file);
            }
            // A game from here on is as one from the files.
            if draft.raster.parts == 1 {
                let values = &mut Arc::make_mut(&mut draft.raster).values;
                (values.par_iter_mut()).for_each(|height| *height = field::as_in_file(*height));
                world.resource_mut::<Lands>().round(file, &draft.raster);
            }
        }
        Ok(())
    })
}
