//! What a model that stands still is from far away: what `far` makes and the engine puts into one mesh with all that is
//! around it. A finished game has it in files, as its models hold no pictures any more that it could be made from.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use glam::{Vec2, Vec3, vec2};
use serde::{Deserialize, Serialize};

/// Texels of one side, which has a quarter of the picture.
pub(crate) const SIDE: usize = 128;
/// What is left free around it, as a part of its size.
const MARGIN: f32 = 0.02;

/// A model that stands still, as its first scene or another has it: some meshes, the finest first, each with how far it is
/// from the model.
#[derive(Serialize, Deserialize)]
pub struct Still {
    pub levels: Vec<Simple>,
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// From four sides, for one of many leaves or many triangles.
    pub views: Option<Views>,
    /// Most of it is leaves, which only the views show well.
    pub is_leafy: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Simple {
    pub places: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// As light is counted.
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub error: f32,
}

/// Pictures of four sides in one: from the front (+Z) and from the right (+X), and in the lower half from behind and from
/// the left.
#[derive(Serialize, Deserialize)]
pub struct Views {
    /// The largest first, each half as wide as the one before; four bytes a texel. The colours are in sRGB, with what is
    /// there in alpha: from a half on, as much of it as there is of the model.
    pub colors: Vec<Vec<u8>>,
    /// Which way it faces, for a square seen from its front: to its right, up, and towards who looks.
    pub normals: Vec<Vec<u8>>,
}

impl Views {
    /// The width of the whole.
    pub const WIDTH: usize = SIDE * 2;
}

/// Where a side looks from, and what is to its right.
pub fn side(index: usize) -> [Vec3; 2] {
    let towards = [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X][index];
    [towards, Vec3::Y.cross(towards)]
}

/// The square on which a side is shown: its middle, and half of its width and height.
pub fn frame(index: usize, low: Vec3, high: Vec3) -> (Vec3, Vec2) {
    let half = (high - low) / 2.0;
    let [_, right] = side(index);
    let size = vec2(half.dot(right.abs()), half.y) * (1.0 + 2.0 * MARGIN);
    (low.midpoint(high), size.max(Vec2::splat(1e-4)))
}

/// Where a finished game has it.
fn place(game: &Path, file: &str, scene: usize) -> PathBuf {
    game.join(".locus/far").join(file).join(scene.to_string())
}

/// Writes it into the files of a game.
pub fn pack(game: &Path, file: &str, scene: usize, still: Option<&Still>) -> Result<(), String> {
    let place = place(game, file, scene);
    let plain = postcard::to_stdvec(&still).map_err(|error| error.to_string())?;
    let pack = || {
        fs::create_dir_all(place.parent().expect("it is in one"))?;
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
        packed.write_all(&plain)?;
        fs::write(&place, packed.finish()?)
    };
    pack().map_err(|error| format!("{}: {error}", place.display()))
}

/// Reads what `pack` has written.
pub fn unpack(game: &Path, file: &str, scene: usize) -> Result<Option<Still>, String> {
    let place = place(game, file, scene);
    let failed = |error: String| format!("{}: {error}", place.display());
    let mut plain = Vec::new();
    let read = fs::read(&place).and_then(|bytes| ZlibDecoder::new(&*bytes).read_to_end(&mut plain));
    read.map_err(|error| failed(error.to_string()))?;
    postcard::from_bytes(&plain).map_err(|error| failed(error.to_string()))
}
