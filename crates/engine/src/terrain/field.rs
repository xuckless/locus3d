//! The heights of a terrain, on a square grid, and what can be asked of them. The triangles of a square are the same here, in
//! the picture and for bodies.

use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;

use avian3d::parry::shape::{HeightField, HeightFieldFlags, SharedShape};
use avian3d::parry::utils::Array2;
use avian3d::prelude::Collider;
use bevy::prelude::*;
use image::ImageFormat;
use rayon::prelude::*;

use super::Terrain;
use super::files::Raster;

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
    /// In rows along X, the first at the back.
    heights: Vec<f32>,
    /// Of a tile, one farther than each border: to the right, in front, to the left and behind. Empty where nothing is.
    pub beyond: [Vec<f32>; 4],
    /// For bodies. Made when it is first asked for after a change.
    shape: OnceLock<SharedShape>,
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
        Self {
            cells,
            tile,
            size,
            heights,
            beyond: default(),
            shape: OnceLock::new(),
        }
    }

    /// About a square a metre, to be sculpted.
    pub fn flat(size: Vec2) -> Self {
        let cells = (size.max_element().ceil() as usize).next_power_of_two();
        Self::new(vec![0.0; (cells.clamp(64, 2048) + 1).pow(2)], size)
    }

    /// One of the grid; beyond its border that of the border.
    pub fn height(&self, x: i32, z: i32) -> f32 {
        let [x, z] = [x, z].map(|at| at.clamp(0, self.cells as i32) as usize);
        self.heights[z * (self.cells as usize + 1) + x]
    }

    /// Which of the `beyond` lies there.
    pub fn rim(by: IVec2) -> Option<usize> {
        [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y]
            .iter()
            .position(|side| *side == by)
    }

    /// How much higher the ground is in front of a place of the grid than behind it, on X or on Y for Z, for each square.
    pub fn slope(&self, at: IVec2, along: IVec2) -> f32 {
        let last = self.cells as i32;
        let there = |to: IVec2| {
            if to.min_element() >= 0 && to.max_element() <= last {
                return Some(self.height(to.x, to.y));
            }
            let side = &self.beyond[Self::rim(to - at)?];
            side.get((to * along.yx()).element_sum() as usize).copied()
        };
        let (behind, front) = (there(at - along), there(at + along));
        // At the border of all there is only one side.
        let steps = i32::from(behind.is_some()) + i32::from(front.is_some());
        let own = self.height(at.x, at.y);
        (front.unwrap_or(own) - behind.unwrap_or(own)) / steps.max(1) as f32
    }

    /// The metres between two heights.
    pub fn step(&self) -> Vec2 {
        self.size / self.cells as f32
    }

    /// Heights side by side along X, from there on.
    pub fn set(&mut self, x: u32, z: u32, heights: impl Iterator<Item = f32>) {
        let from = (z * (self.cells + 1) + x) as usize;
        for (height, new) in self.heights[from..].iter_mut().zip(heights) {
            *height = new;
        }
        self.shape.take();
    }

    /// One of the two triangles of a square, which meet between the corner right behind and the one left in front: the
    /// height that its plane has at the corner left behind, and how much it rises along the whole square.
    fn triangle(&self, square: IVec2, is_first: bool) -> (f32, Vec2) {
        let IVec2 { x, y: z } = square;
        let (right, front) = (self.height(x + 1, z), self.height(x, z + 1));
        match is_first {
            true => {
                let corner = self.height(x, z);
                (corner, vec2(right - corner, front - corner))
            }
            false => {
                let corner = self.height(x + 1, z + 1);
                (right + front - corner, vec2(corner - front, corner - right))
            }
        }
    }

    fn normal(&self, slope: Vec2) -> Vec3 {
        let rise = slope / self.step();
        vec3(-rise.x, 1.0, -rise.y).normalize()
    }

    /// The height below or above a place, and which way the ground faces there. None beyond the border.
    pub fn at(&self, place: Vec2) -> Option<(f32, Vec3)> {
        let on_grid = (place + self.size / 2.0) / self.step();
        if on_grid.min_element() < 0.0 || on_grid.max_element() > self.cells as f32 {
            return None;
        }
        let square = on_grid.floor().min(Vec2::splat(self.cells as f32 - 1.0));
        let part = on_grid - square;
        let (height, slope) = self.triangle(square.as_ivec2(), part.element_sum() <= 1.0);
        Some((height + slope.dot(part), self.normal(slope)))
    }

    /// Where a line comes down on the ground first. From below it meets nothing, as nothing is seen from there.
    pub fn ray(&self, from: Vec3, direction: Vec3) -> Option<Met> {
        /// Between two triangles rounding must not let it through. In metres.
        const GAP: f32 = 0.002;
        let most = self.cells as f32;
        // In squares, as it goes over the grid.
        let start = (from.xz() + self.size / 2.0) / self.step();
        let way = direction.xz() / self.step();
        let (mut now, mut end) = (0.0_f32, f32::INFINITY);
        for (start, way) in [(start.x, way.x), (start.y, way.y)] {
            if way == 0.0 {
                if !(0.0..=most).contains(&start) {
                    return None;
                }
                continue;
            }
            let (a, b) = (-start / way, (most - start) / way);
            (now, end) = (now.max(a.min(b)), end.min(a.max(b)));
        }
        let mut square = (start + way * now).floor();
        square = square.clamp(Vec2::ZERO, Vec2::splat(most - 1.0));
        while now <= end {
            let leaves = |start: f32, way: f32, square: f32| match way {
                0.0 => f32::INFINITY,
                way => (square + if way > 0.0 { 1.0 } else { 0.0 } - start) / way,
            };
            let out = vec2(
                leaves(start.x, way.x, square.x),
                leaves(start.y, way.y, square.y),
            );
            let next = out.min_element().min(end).max(now);
            let sum = |at: f32| (start + way * at - square).element_sum();
            // Where it goes from one triangle to the other.
            let turn = now + (1.0 - sum(now)) / way.element_sum();
            let turn = if turn > now && turn < next {
                turn
            } else {
                next
            };
            for (now, next) in [(now, turn), (turn, next)] {
                let middle = if next.is_finite() {
                    now.midpoint(next)
                } else {
                    now
                };
                let (height, slope) = self.triangle(square.as_ivec2(), sum(middle) <= 1.0);
                let above = |at: f32| {
                    let part = start + way * at - square;
                    from.y + direction.y * at - height - slope.dot(part)
                };
                let (gap, sinks) = (above(now), slope.dot(way) - direction.y);
                if gap < -GAP || sinks <= 0.0 {
                    continue;
                }
                let distance = now + gap.max(0.0) / sinks;
                if distance <= next + GAP / sinks {
                    let normal = self.normal(slope);
                    return Some(Met { distance, normal });
                }
            }
            if next >= end {
                return None;
            }
            now = next;
            match out.x <= out.y {
                true => square.x += way.x.signum(),
                false => square.y += way.y.signum(),
            }
            if square.min_element() < 0.0 || square.max_element() > most - 1.0 {
                return None;
            }
        }
        None
    }

    /// As the picture of this terrain.
    pub fn raster(&self, terrain: &Terrain) -> Raster {
        Raster {
            side: self.cells + 1,
            parts: 1,
            values: (self.heights.par_iter())
                .map(|height| terrain.share(*height))
                .collect(),
        }
    }

    pub fn collider(&self) -> Collider {
        let shape = self.shape.get_or_init(|| {
            let side = self.cells as usize + 1;
            let by_column = (0..side * side)
                .into_par_iter()
                .map(|index| self.heights[index % side * side + index / side])
                .collect();
            SharedShape::new(HeightField::with_flags(
                Array2::new(side, side, by_column),
                vec3(self.size.x, 1.0, self.size.y),
                // As for meshes: else a body that slides over it stumbles at the edges between its triangles.
                HeightFieldFlags::FIX_INTERNAL_EDGES,
            ))
        });
        shape.clone().into()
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

/// Heights from 0 to 1 as `read` reads them from a file of this name.
pub fn write(name: &str, side: u32, heights: &[f32]) -> Result<Vec<u8>, String> {
    let numbers: Vec<u16> = heights.par_iter().map(|height| number(*height)).collect();
    if !name.ends_with(".png") {
        return Ok(numbers.into_iter().flat_map(u16::to_le_bytes).collect());
    }
    let picture = image::ImageBuffer::<image::Luma<u16>, _>::from_raw(side, side, numbers);
    let mut bytes = Vec::new();
    (picture.expect("a square"))
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// The same height as a file holds it.
pub fn as_in_file(height: f32) -> f32 {
    f32::from(number(height)) / f32::from(u16::MAX)
}

fn number(height: f32) -> u16 {
    (height * f32::from(u16::MAX)).round() as u16
}
