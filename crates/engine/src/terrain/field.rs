//! The heights of a terrain, on a square grid, and what can be asked of them. The triangles of a square are the same here, in
//! the picture and for bodies.

use std::path::Path;

use avian3d::parry::query::{Ray, RayCast};
use avian3d::parry::shape::{HeightField, HeightFieldFlags, SharedShape};
use avian3d::parry::utils::Array2;
use avian3d::prelude::Collider;
use bevy::prelude::*;
use rayon::prelude::*;

/// A terrain is drawn in at most this many tiles to a side.
const TILES: u32 = 32;
/// The least squares of a tile to a side.
const SMALL: u32 = 32;

pub struct Field {
    /// Squares to a side; there is one height more.
    pub cells: u32,
    /// Squares of a tile to a side, a power of two.
    pub tile: u32,
    /// In metres.
    pub size: Vec2,
    shape: SharedShape,
}

/// Where a line meets the ground, as the terrain's entity sees it.
pub struct Met {
    pub distance: f32,
    pub normal: Vec3,
}

impl Field {
    /// From heights in rows along X, the first at the back, in metres. A grid that can't be cut into tiles is made a little
    /// finer.
    pub fn new(heights: Vec<f32>, size: Vec2) -> Self {
        let count = heights.len().isqrt() as u32;
        let mut tile = SMALL;
        while (count - 1).div_ceil(tile) > TILES {
            tile *= 2;
        }
        let cells = (count - 1).next_multiple_of(tile);
        let heights = match cells + 1 == count {
            true => heights,
            false => refine(&heights, count, cells + 1),
        };
        let side = cells as usize + 1;
        let by_column = (0..side * side)
            .into_par_iter()
            .map(|index| heights[index % side * side + index / side])
            .collect();
        let shape = HeightField::with_flags(
            Array2::new(side, side, by_column),
            vec3(size.x, 1.0, size.y),
            // As for meshes: else a body that slides over it stumbles at the edges between its triangles.
            HeightFieldFlags::FIX_INTERNAL_EDGES,
        );
        Self {
            cells,
            tile,
            size,
            shape: SharedShape::new(shape),
        }
    }

    pub fn flat(size: Vec2) -> Self {
        Self::new(vec![0.0; (SMALL as usize + 1).pow(2)], size)
    }

    fn shape(&self) -> &HeightField {
        self.shape.as_heightfield().expect("made as one")
    }

    /// One of the grid; beyond its border that of the border.
    pub fn height(&self, x: i32, z: i32) -> f32 {
        let [x, z] = [x, z].map(|at| at.clamp(0, self.cells as i32) as usize);
        self.shape().heights()[(z, x)]
    }

    /// The metres between two heights.
    pub fn step(&self) -> Vec2 {
        self.size / self.cells as f32
    }

    /// The height below or above a place, and which way the ground faces there. None beyond the border.
    pub fn at(&self, place: Vec2) -> Option<(f32, Vec3)> {
        let step = self.step();
        let on_grid = (place + self.size / 2.0) / step;
        if on_grid.min_element() < 0.0 || on_grid.max_element() > self.cells as f32 {
            return None;
        }
        let from = on_grid.floor().min(Vec2::splat(self.cells as f32 - 1.0));
        let part = on_grid - from;
        let (x, z) = (from.x as i32, from.y as i32);
        // The two triangles of a square meet between the corner right behind and the one left in front.
        let (right, front) = (self.height(x + 1, z), self.height(x, z + 1));
        let (corner, slope, part) = match part.element_sum() <= 1.0 {
            true => {
                let corner = self.height(x, z);
                (corner, vec2(right - corner, front - corner), part)
            }
            false => {
                let corner = self.height(x + 1, z + 1);
                (corner, vec2(corner - front, corner - right), part - 1.0)
            }
        };
        let rise = slope / step;
        let normal = vec3(-rise.x, 1.0, -rise.y).normalize();
        Some((corner + slope.dot(part), normal))
    }

    pub fn ray(&self, from: Vec3, direction: Vec3) -> Option<Met> {
        let ray = Ray::new(from, direction);
        let hit = (self.shape()).cast_local_ray_and_get_normal(&ray, f32::MAX, true)?;
        Some(Met {
            distance: hit.time_of_impact,
            normal: hit.normal,
        })
    }

    pub fn collider(&self) -> Collider {
        self.shape.clone().into()
    }
}

/// The same ground with more heights to a side.
fn refine(heights: &[f32], from: u32, to: u32) -> Vec<f32> {
    let share = (from - 1) as f32 / (to - 1) as f32;
    let height = |x: u32, z: u32| heights[(z.min(from - 1) * from + x.min(from - 1)) as usize];
    (0..to * to)
        .into_par_iter()
        .map(|index| {
            let [x, z] = [index % to, index / to].map(|at| at as f32 * share);
            let (x0, z0) = (x as u32, z as u32);
            let row = |z: u32| height(x0, z).lerp(height(x0 + 1, z), x.fract());
            row(z0).lerp(row(z0 + 1), z.fract())
        })
        .collect()
}

/// Reads heights from 0 to 1: a grey picture, best a PNG of 16 bits, or a .raw or .r16 file of nothing but numbers of 16
/// bits, the low byte first.
pub fn read(path: &Path) -> Result<Vec<f32>, String> {
    let failed = |error: String| format!("{}: {error}", path.display());
    let extension = path.extension().and_then(|extension| extension.to_str());
    let (width, height, heights) = match extension {
        Some("raw" | "r16") => {
            let bytes = std::fs::read(path).map_err(|error| failed(error.to_string()))?;
            let heights: Vec<u16> = (bytes.as_chunks::<2>().0.iter())
                .map(|bytes| u16::from_le_bytes(*bytes))
                .collect();
            let side = heights.len().isqrt();
            (side, heights.len() / side.max(1), heights)
        }
        _ => {
            let picture = image::open(path)
                .map_err(|error| failed(error.to_string()))?
                .into_luma16();
            let (width, height) = picture.dimensions();
            (width as usize, height as usize, picture.into_raw())
        }
    };
    if width != height || width < 2 || width * height != heights.len() {
        return Err(failed(format!(
            "heights are a square of numbers, not {width} by {height}"
        )));
    }
    let heights = heights.into_par_iter();
    Ok(heights
        .map(|height| f32::from(height) / f32::from(u16::MAX))
        .collect())
}
