//! A model drawn from its four sides, in colours and in the directions that it faces, to stand for it far away on two upright
//! squares that cross: a tree of ten thousand leaves is eight triangles then. Drawn here and not by the GPU, so that a
//! machine without one can do it too.

use glam::{Vec2, Vec3, vec2};
use rayon::prelude::*;

use super::{Heap, srgb};

/// Texels of one side, which has a quarter of the picture.
const SIDE: usize = 128;
/// Along a texel, when it is drawn.
const FINER: usize = 4;
/// The smallest version has so many texels of one side: in smaller ones the four would run into each other.
const LEAST: usize = 8;
/// What is left free around it, as a part of its size.
const MARGIN: f32 = 0.02;

/// Pictures of four sides in one: from the front (+Z) and from the right (+X), and in the lower half from behind and from
/// the left.
pub struct Views {
    /// The largest first, each half as wide as the one before; four bytes a texel. The colours are in sRGB, with what is
    /// there in alpha: from a half on, as much of it as there is of the model.
    pub colors: Vec<Vec<u8>>,
    /// Which way it faces, for a square seen from its front: to its right, up, and towards who looks.
    pub normals: Vec<Vec<u8>>,
}

/// What of the model is at a texel: how much, and the colour and direction times that.
#[derive(Clone, Copy, Default)]
struct Texel {
    there: f32,
    color: Vec3,
    normal: Vec3,
}

impl Texel {
    fn mean(texels: impl IntoIterator<Item = Self>) -> Self {
        let mut sum = Self::default();
        let mut count = 0.0;
        for texel in texels {
            sum.there += texel.there;
            sum.color += texel.color;
            sum.normal += texel.normal;
            count += 1.0;
        }
        Self {
            there: sum.there / count,
            color: sum.color / count,
            normal: sum.normal / count,
        }
    }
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

impl Views {
    /// The width of the whole.
    pub const WIDTH: usize = SIDE * 2;

    pub(super) fn draw(heap: &Heap, low: Vec3, high: Vec3) -> Self {
        let sides: Vec<Vec<Texel>> = (0..4)
            .into_par_iter()
            .map(|index| draw(heap, index, frame(index, low, high)))
            .collect();
        let mut made = Self {
            colors: Vec::new(),
            normals: Vec::new(),
        };
        let mut side = SIDE;
        let mut sides = sides;
        while side >= LEAST {
            let width = side * 2;
            let mut colors = vec![0; width * width * 4];
            let mut normals = vec![0; width * width * 4];
            for (index, texels) in sides.iter().enumerate() {
                let scale = to_be_as_much(texels);
                let spread = spread(texels, side);
                for (at, (texel, around)) in texels.iter().zip(spread).enumerate() {
                    let (x, y) = (at % side + index % 2 * side, at / side + index / 2 * side);
                    let to = (y * width + x) * 4;
                    let there = (texel.there * scale).min(1.0);
                    let color = around.color / around.there.max(1e-6);
                    let normal = around.normal.normalize_or(Vec3::Z) * 0.5 + 0.5;
                    let byte = |part: f32| (part * 255.0).round() as u8;
                    let [r, g, b] = color
                        .to_array()
                        .map(|part| byte(srgb(part.clamp(0.0, 1.0))));
                    colors[to..to + 4].copy_from_slice(&[r, g, b, byte(there)]);
                    let [x, y, z] = normal.to_array().map(byte);
                    normals[to..to + 4].copy_from_slice(&[x, y, z, 255]);
                }
            }
            made.colors.push(colors);
            made.normals.push(normals);
            let half = side / 2;
            for texels in &mut sides {
                *texels = (0..half * half)
                    .map(|at| {
                        let corner = at / half * 2 * side + at % half * 2;
                        let four = [corner, corner + 1, corner + side, corner + side + 1];
                        Texel::mean(four.map(|at| texels[at]))
                    })
                    .collect();
            }
            side = half;
        }
        made
    }
}

/// What the alphas have to be multiplied by, so that those of a half and more are as large a part of all as the model is.
/// Else a tree gets thinner with each smaller version.
fn to_be_as_much(texels: &[Texel]) -> f32 {
    let all: f32 = texels.iter().map(|texel| texel.there).sum();
    let mut sorted: Vec<f32> = texels.iter().map(|texel| texel.there).collect();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let last = (all.round() as usize).clamp(1, texels.len()) - 1;
    match sorted[last] {
        0.0 => 1.0,
        least => 0.5 / least * 1.001,
    }
}

/// The texels with those that have nothing filled from beside, as a picture that is magnified mixes them in.
fn spread(texels: &[Texel], side: usize) -> Vec<Texel> {
    let mut all = texels.to_vec();
    for _ in 0..4 {
        let last = all.clone();
        for (at, texel) in all.iter_mut().enumerate() {
            if texel.there > 0.0 {
                continue;
            }
            let (x, y) = (at % side, at / side);
            let beside = [
                (x > 0).then(|| at - 1),
                (x + 1 < side).then(|| at + 1),
                (y > 0).then(|| at - side),
                (y + 1 < side).then(|| at + side),
            ];
            let beside = beside.into_iter().flatten().map(|at| last[at]);
            let beside: Vec<Texel> = beside.filter(|texel| texel.there > 0.0).collect();
            if !beside.is_empty() {
                *texel = Texel::mean(beside);
            }
        }
    }
    all
}

fn draw(heap: &Heap, index: usize, (middle, half): (Vec3, Vec2)) -> Vec<Texel> {
    const FINE: usize = SIDE * FINER;
    let [towards, right] = side(index);
    let mut nearest = vec![f32::NEG_INFINITY; FINE * FINE];
    let mut texels = vec![Texel::default(); FINE * FINE];
    for (triangle, three) in heap.triangles.iter().enumerate() {
        let paint = &heap.paints[usize::from(heap.painted[triangle])];
        let corners = three.map(|corner| &heap.corners[corner as usize]);
        let seen = corners.map(|corner| {
            let from = Vec3::from(corner.place) - middle;
            let on = vec2(from.dot(right), -from.y) / half * 0.5 + 0.5;
            (on * FINE as f32, from.dot(towards))
        });
        let [a, b, c] = seen.map(|(on, _)| on);
        let area = (b - a).perp_dot(c - a);
        // Counterclockwise is the front, but down is up here.
        let is_front = area < 0.0;
        if area == 0.0 || !(is_front || paint.double_sided) {
            continue;
        }
        let low = a.min(b).min(c).max(Vec2::ZERO).as_usizevec2();
        let high = a.max(b).max(c).min(Vec2::splat(FINE as f32 - 1.0));
        if high.min_element() < 0.0 {
            continue;
        }
        let high = high.as_usizevec2();
        for y in low.y..=high.y {
            for x in low.x..=high.x {
                let at = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let shares = [
                    (b - at).perp_dot(c - at),
                    (c - at).perp_dot(a - at),
                    (a - at).perp_dot(b - at),
                ]
                .map(|part| part / area);
                if shares.iter().any(|share| *share < 0.0) {
                    continue;
                }
                let depth: f32 = seen
                    .iter()
                    .zip(shares)
                    .map(|((_, depth), by)| depth * by)
                    .sum();
                let to = y * FINE + x;
                if depth <= nearest[to] {
                    continue;
                }
                let [r, g, b, is_there] = heap.at(paint, *three, shares);
                if is_there == 0.0 {
                    continue;
                }
                nearest[to] = depth;
                let normals = corners.iter().zip(shares);
                let normal: Vec3 = normals
                    .map(|(corner, share)| Vec3::from(corner.normal) * share)
                    .sum();
                let normal = if is_front { normal } else { -normal };
                texels[to] = Texel {
                    there: 1.0,
                    color: Vec3::new(r, g, b),
                    normal: Vec3::new(normal.dot(right), normal.y, normal.dot(towards)),
                };
            }
        }
    }
    (0..SIDE * SIDE)
        .map(|at| {
            let (x, y) = (at % SIDE * FINER, at / SIDE * FINER);
            let fine = (0..FINER * FINER).map(|fine| (y + fine / FINER) * FINE + x + fine % FINER);
            Texel::mean(fine.map(|at| texels[at]))
        })
        .collect()
}
