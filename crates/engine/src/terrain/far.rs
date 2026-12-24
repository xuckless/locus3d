//! A terrain from far away: a grid of few squares, with the mean colours of its surfaces on their corners.

use std::path::Path;

use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use image::RgbaImage;
use image::imageops::{FilterType, resize};

use super::files::Drafts;
use super::scatter::{self, Scatter};
use super::{BESIDE, Field, Plot, Terrain, dig, tiles};
use crate::cells::far::Mold;
use crate::material::{self, MaterialFile};

/// Squares to a side that it has at most, and where it is seen from the nearest at least.
const MOST: u32 = 128;
const LEAST: u32 = 64;

/// A terrain that is read for this alone.
pub struct Afar {
    terrain: Terrain,
    field: Field,
    painted: RgbaImage,
}

impl Afar {
    pub fn read(terrain: Terrain, drafts: &Drafts, assets: &Path) -> Result<Self, String> {
        let (field, _, painted) = dig(&terrain, drafts, assets)?;
        Ok(Self {
            terrain,
            field,
            painted,
        })
    }

    /// The files that it is read from.
    pub fn files(terrain: &Terrain) -> impl Iterator<Item = String> {
        let beside = BESIDE.map(|by| tiles::beside(&terrain.heights, by));
        let own = [&terrain.heights, &terrain.weights].map(|file| Some(file.clone()));
        let all = own.into_iter().chain(beside).flatten();
        all.filter(|file| !file.is_empty())
    }

    /// What its surfaces are, plain where a file is wrong.
    pub fn looks(terrain: &Terrain, registry: &TypeRegistry, project: &Path) -> Vec<MaterialFile> {
        let look = |layer: &super::Layer| match &*layer.material {
            "" => layer.look(),
            file => material::read(registry, project, file).unwrap_or_default(),
        };
        terrain.surfaces.iter().map(look).collect()
    }

    /// Where the copies of a `Scatter` stand.
    pub fn places(&self, scatter: &Scatter) -> Vec<Transform> {
        let plot = Plot {
            terrain: &self.terrain,
            field: &self.field,
            painted: &self.painted,
        };
        scatter::places(scatter, plot)
    }

    /// How far a grid of so many squares to a side is from the ground, in metres.
    fn error(&self, squares: u32) -> f32 {
        let (cells, step) = (self.field.cells, self.field.cells / squares);
        // The same for a fine grid as for a coarse one.
        let stride = (cells / 256).max(1);
        let height = |x: u32, z: u32| self.field.height(x as i32, z as i32);
        let mut most = 0.0_f32;
        for z in (0..cells).step_by(stride as usize) {
            for x in (0..cells).step_by(stride as usize) {
                let (left, back) = (x / step * step, z / step * step);
                let (right, front) = (left + step, back + step);
                let part = vec2((x - left) as f32, (z - back) as f32) / step as f32;
                let behind = height(left, back).lerp(height(right, back), part.x);
                let before = height(left, front).lerp(height(right, front), part.x);
                most = most.max((behind.lerp(before, part.y) - height(x, z)).abs());
            }
        }
        most
    }

    /// Adds it with the fewest squares that are not farther off than `error`. `colors` are those of its surfaces, and
    /// `ring` says how often the distance has doubled.
    pub fn cover(&self, colors: &[Vec3], at: Affine3A, ring: u32, error: f32, mold: &mut Mold) {
        let field = &self.field;
        let mut squares = (LEAST >> ring).clamp(4, field.cells);
        while squares < MOST.min(field.cells) && self.error(squares) > error {
            squares *= 2;
        }
        let side = squares + 1;
        let step = (field.cells / squares) as i32;
        let weights = resize(&self.painted, side, side, FilterType::Triangle);
        let turn = at.matrix3.inverse().transpose();
        let first = mold.places.len() as u32;
        let grid = |x: u32, z: u32| first + z * side + x;
        for z in 0..side {
            for x in 0..side {
                let place = ivec2(x as i32, z as i32) * step;
                let flat = (place.as_vec2() / field.cells as f32 - 0.5) * field.size;
                let height = field.height(place.x, place.y);
                let last = field.cells as i32;
                let rise = |along: IVec2| {
                    let (behind, front) = (place - along * step, place + along * step);
                    let is_inside = behind.min_element() >= 0 && front.max_element() <= last;
                    match is_inside {
                        true => {
                            let rise =
                                field.height(front.x, front.y) - field.height(behind.x, behind.y);
                            rise / (2 * step) as f32
                        }
                        // The same as what lies beside it has there.
                        false => field.slope(place, along),
                    }
                };
                let slope = vec2(rise(IVec2::X), rise(IVec2::Y)) / field.step();
                let normal = turn * vec3a(-slope.x, 1.0, -slope.y);
                let weights = weights.get_pixel(x, z).0.map(f32::from);
                let (mut color, mut all) = (Vec3::ZERO, 0.0);
                for (weight, own) in weights.iter().zip(colors) {
                    color += *own * *weight;
                    all += weight;
                }
                mold.places
                    .push(at.transform_point3(vec3(flat.x, height, flat.y)));
                mold.normals.push(normal.normalize().into());
                mold.colors.push(color / all.max(1.0));
            }
        }
        for z in 0..squares {
            for x in 0..squares {
                let [a, b] = [grid(x, z), grid(x + 1, z)];
                let [c, d] = [grid(x, z + 1), grid(x + 1, z + 1)];
                mold.indices.extend([a, c, b, b, c, d]);
            }
        }
        // What lies beside it may have other squares: a skirt hides the gaps.
        let skirt = Vec3::Y * (error * 4.0).max(0.5);
        let last = squares;
        for at in 0..squares {
            let edges = [
                [grid(at + 1, 0), grid(at, 0)],
                [grid(at, last), grid(at + 1, last)],
                [grid(0, at), grid(0, at + 1)],
                [grid(last, at + 1), grid(last, at)],
            ];
            for edge in edges {
                let below = mold.places.len() as u32;
                for corner in edge {
                    let corner = corner as usize;
                    mold.places.push(mold.places[corner] - skirt);
                    mold.normals.push(mold.normals[corner]);
                    mold.colors.push(mold.colors[corner]);
                }
                let [a, b] = edge;
                mold.indices.extend([a, below, b, b, below, below + 1]);
            }
        }
    }
}
