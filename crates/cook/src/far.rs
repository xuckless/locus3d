//! What a figure is from far away: all that hangs on its bones as one mesh of few triangles, whose corners have the colours
//! of its pictures, and which only the bones move that matter then. A person of twenty meshes and hundreds of bones costs as
//! much to draw at the horizon as up close otherwise, and in every shadow map again.

use std::collections::{BTreeMap, BTreeSet};

use gltf::material::AlphaMode;
use gltf::mesh::Mode;
use image::RgbImage;
use image::imageops::FilterType;
use meshopt::{SimplifyOptions, VertexDataAdapter};
use rayon::prelude::*;

use crate::hidden::Form;
use crate::mesh::{self, Stream};

/// Triangles that it may have.
const TRIANGLES: usize = 3000;
/// What it has to spare to be worth its place: so many times that.
const WORTH: usize = 2;
/// A bone that has less of all corners than this moves with the one above it.
const LEAST: f32 = 0.004;

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Corner {
    place: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    bones: [u16; 4],
    weights: [f32; 4],
}

pub struct Far {
    /// By their names in glTF, in the order of the alphabet.
    pub streams: Vec<(&'static str, &'static str, u64, Stream)>,
    pub indices: Vec<u32>,
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// Which of the skin's bones it has.
    pub bones: Vec<usize>,
    pub metallic: f32,
    pub roughness: f32,
    pub double_sided: bool,
    /// How far, in the units of the mesh, it is from what it stands for.
    pub error: f32,
}

/// Pictures small enough that a texel is what a corner stands for, as light is counted.
type Pictures = BTreeMap<usize, Option<RgbImage>>;

fn linear(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    match value <= 0.04045 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}

/// The figure that these nodes are, which have the same skin; None if one far form would not save much. `load` reads an image
/// by its index, and `above` is the nearest bone over each bone of the skin.
pub fn figure(
    nodes: &[gltf::Node],
    buffers: &[impl AsRef<[u8]>],
    above: &[Option<usize>],
    mut load: impl FnMut(usize) -> Option<RgbImage>,
) -> Option<Far> {
    const SIDE: u32 = 256;
    let mut pictures = Pictures::new();
    let mut picture = |pictures: &mut Pictures, index: usize| {
        (pictures.entry(index)).or_insert_with(|| {
            let image = load(index)?;
            let [width, height] = [image.width(), image.height()].map(|side| side.min(SIDE));
            Some(image::imageops::resize(
                &image,
                width,
                height,
                FilterType::Triangle,
            ))
        });
    };
    let mut corners: Vec<Corner> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // Of all surfaces by their areas.
    let (mut metallic, mut roughness, mut area) = (0.0, 0.0, 0.0);
    let mut double_sided = false;
    for primitive in nodes.iter().filter_map(gltf::Node::mesh).flat_map(|mesh| {
        // The iterator borrows the mesh.
        mesh.primitives().collect::<Vec<_>>()
    }) {
        let material = primitive.material();
        if primitive.mode() != Mode::Triangles || material.alpha_mode() == AlphaMode::Blend {
            continue;
        }
        let reader = primitive.reader(|buffer| Some(buffers.get(buffer.index())?.as_ref()));
        let (Some(places), Some(normals), Some(bones), Some(weights)) = (
            reader.read_positions(),
            reader.read_normals(),
            reader.read_joints(0),
            reader.read_weights(0),
        ) else {
            continue;
        };
        let first = corners.len();
        let all = places.zip(normals);
        let all = all.zip(bones.into_u16()).zip(weights.into_f32());
        corners.extend(all.map(|(((place, normal), bones), weights)| Corner {
            place,
            normal,
            color: [1.0; 3],
            bones,
            weights,
        }));
        let count = corners.len() - first;
        let own: Vec<u32> = match reader.read_indices() {
            Some(indices) => indices.into_u32().collect(),
            None => (0..count as u32).collect(),
        };
        let pbr = material.pbr_metallic_roughness();
        let factor = pbr.base_color_factor();
        let mut tints = reader.read_colors(0).map(|colors| colors.into_rgb_f32());
        let texture = pbr.base_color_texture();
        let image = texture.as_ref().map(|info| info.texture().source().index());
        if let Some(image) = image {
            picture(&mut pictures, image);
        }
        let mut uvs = (texture.as_ref())
            .and_then(|info| Some(reader.read_tex_coords(info.tex_coord())?.into_f32()));
        let moved = texture
            .as_ref()
            .and_then(gltf::texture::Info::texture_transform);
        let (offset, scale) = moved.map_or(([0.0; 2], [1.0; 2]), |by| (by.offset(), by.scale()));
        let image = image.and_then(|image| pictures[&image].as_ref());
        for corner in &mut corners[first..] {
            let tint = tints.as_mut().and_then(Iterator::next).unwrap_or([1.0; 3]);
            let uv = uvs.as_mut().and_then(Iterator::next);
            let texel = image.zip(uv).map_or([1.0; 3], |(image, uv)| {
                let at = |part: usize, side: u32| {
                    let at = (uv[part] * scale[part] + offset[part]).rem_euclid(1.0);
                    ((at * side as f32) as u32).min(side - 1)
                };
                (image
                    .get_pixel(at(0, image.width()), at(1, image.height()))
                    .0)
                    .map(linear)
            });
            corner.color = std::array::from_fn(|at| factor[at] * tint[at] * texel[at]);
        }
        let own_area: f32 = (own.as_chunks::<3>().0.iter())
            .filter_map(|three| {
                let place = |at: u32| corners[first..].get(at as usize).map(|corner| corner.place);
                Some(size([place(three[0])?, place(three[1])?, place(three[2])?]))
            })
            .sum();
        let mean = |channel: usize| {
            let info = pbr.metallic_roughness_texture();
            let index = info.map(|info| info.texture().source().index());
            index.map(|index| (index, channel))
        };
        let mut worked = |factor: f32, part: Option<(usize, usize)>| {
            let Some((index, channel)) = part else {
                return factor;
            };
            picture(&mut pictures, index);
            pictures[&index].as_ref().map_or(factor, |image| {
                let sum: u64 = image
                    .pixels()
                    .map(|pixel| u64::from(pixel.0[channel]))
                    .sum();
                factor * sum as f32 / 255.0 / (image.width() * image.height()) as f32
            })
        };
        metallic += own_area * worked(pbr.metallic_factor(), mean(2));
        roughness += own_area * worked(pbr.roughness_factor(), mean(1));
        area += own_area;
        double_sided |= material.double_sided();
        indices.extend(own.iter().map(|corner| corner + first as u32));
    }
    let is_broken = indices
        .iter()
        .any(|corner| *corner as usize >= corners.len());
    if is_broken || indices.len() < TRIANGLES * 3 * WORTH || area <= 0.0 {
        return None;
    }

    let places = corners.iter().map(|corner| corner.place);
    let form = Form::new(places, &indices)?;
    indices = (indices.as_chunks::<3>().0.par_iter().enumerate())
        .filter(|(at, _)| form.is_seen(*at as u32, double_sided))
        .flat_map_iter(|(_, triangle)| *triangle)
        .collect();
    let places = bytemuck::cast_slice(&corners);
    let places = VertexDataAdapter::new(places, size_of::<Corner>(), 0).ok()?;
    let looks: Vec<[f32; 6]> = (corners.iter())
        .map(|Corner { normal, color, .. }| {
            let ([x, y, z], [r, g, b]) = (*normal, *color);
            [x, y, z, r, g, b]
        })
        .collect();
    let mut error = 0.0;
    let seen = indices;
    let mut indices = meshopt::simplify_with_attributes_and_locks(
        &seen,
        &places,
        bytemuck::cast_slice(&looks),
        &[0.2, 0.2, 0.2, 0.4, 0.4, 0.4],
        size_of::<[f32; 6]>(),
        // One for each corner, as the C code below reads them even where there are none.
        &vec![false; corners.len()],
        TRIANGLES * 3,
        1.0,
        // Pictures no longer lie on it, so it need not keep their borders.
        SimplifyOptions::Permissive | SimplifyOptions::Prune,
        Some(&mut error),
    );
    if indices.is_empty() {
        return None;
    }
    // What a corner has as its colour was a picture between it and the next.
    let edge = (area / (indices.len() / 3) as f32).sqrt();
    let error = (error * meshopt::simplify_scale(&places)).max(edge * 0.75);
    let colors = blend(&corners, &seen, &indices);
    for (corner, color) in colors {
        corners[corner as usize].color = color;
    }

    let mut shares = vec![0.0; above.len()];
    for corner in &indices {
        let Corner { bones, weights, .. } = &corners[*corner as usize];
        for (bone, weight) in bones.iter().zip(weights) {
            *shares.get_mut(usize::from(*bone))? += weight / indices.len() as f32;
        }
    }
    let depth = |bone: usize| std::iter::successors(Some(bone), |bone| above[*bone]).count();
    let mut deepest: Vec<usize> = (0..above.len()).collect();
    deepest.sort_by_key(|bone| std::cmp::Reverse(depth(*bone)));
    let mut stands_for: Vec<usize> = (0..above.len()).collect();
    for bone in &deepest {
        if shares[*bone] < LEAST
            && let Some(over) = above[*bone]
        {
            shares[over] += std::mem::take(&mut shares[*bone]);
            stands_for[*bone] = over;
        }
    }
    let kept: Vec<usize> = (0..above.len())
        .filter(|bone| shares[*bone] > 0.0)
        .collect();
    let moves = |bone: u16| {
        let mut bone = usize::from(bone);
        while stands_for[bone] != bone {
            bone = stands_for[bone];
        }
        kept.binary_search(&bone).unwrap_or(0)
    };
    for corner in &mut corners {
        let mut merged: Vec<(usize, f32)> = Vec::new();
        for (bone, weight) in corner.bones.iter().zip(corner.weights) {
            if weight <= 0.0 || usize::from(*bone) >= above.len() {
                continue;
            }
            let bone = moves(*bone);
            match merged.iter_mut().find(|(other, _)| *other == bone) {
                Some((_, sum)) => *sum += weight,
                None => merged.push((bone, weight)),
            }
        }
        let sum: f32 = merged.iter().map(|(_, weight)| weight).sum();
        merged.resize(4, (0, 0.0));
        corner.bones = std::array::from_fn(|at| merged[at].0 as u16);
        corner.weights = std::array::from_fn(|at| merged[at].1 / sum.max(f32::MIN_POSITIVE));
    }

    const FLOAT: u64 = 5126;
    const SHORT: u64 = 5123;
    let stream = |bytes: Vec<u8>| Stream {
        size: bytes.len() / corners.len(),
        data: bytes,
    };
    let of = |get: &dyn Fn(&Corner) -> Vec<u8>| stream(corners.iter().flat_map(get).collect());
    let mut streams = vec![
        of(&|corner| bytemuck::bytes_of(&corner.color).to_vec()),
        of(&|corner| bytemuck::bytes_of(&corner.bones).to_vec()),
        of(&|corner| bytemuck::bytes_of(&corner.normal).to_vec()),
        of(&|corner| bytemuck::bytes_of(&corner.place).to_vec()),
        of(&|corner| bytemuck::bytes_of(&corner.weights).to_vec()),
    ];
    let count = corners.len();
    indices = mesh::order(&mut streams, Some(indices), count, Some(3), false);
    let about = [
        ("COLOR_0", "VEC3", FLOAT),
        ("JOINTS_0", "VEC4", SHORT),
        ("NORMAL", "VEC3", FLOAT),
        ("POSITION", "VEC3", FLOAT),
        ("WEIGHTS_0", "VEC4", FLOAT),
    ];
    let places: Vec<[f32; 3]> = bytemuck::pod_collect_to_vec(&streams[3].data);
    let most = |pick: fn(f32, f32) -> f32| {
        (places.iter().copied())
            .reduce(|a, b| std::array::from_fn(|at| pick(a[at], b[at])))
            .expect("it has triangles")
    };
    Some(Far {
        low: most(f32::min),
        high: most(f32::max),
        streams: (about.into_iter().zip(streams))
            .map(|((name, shape, kind), stream)| (name, shape, kind, stream))
            .collect(),
        indices,
        bones: kept,
        metallic: metallic / area,
        roughness: roughness / area,
        double_sided,
        error,
    })
}

/// The colours of those corners that are left: what lies around each, by its area. A corner's own is that of a point, and
/// laces have more of them than a shoe.
fn blend(corners: &[Corner], all: &[u32], left: &[u32]) -> Vec<(u32, [f32; 3])> {
    let left: Vec<u32> = left
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    let nearest = |triangle: &[u32; 3]| {
        let three = triangle.map(|corner| &corners[corner as usize]);
        let mean = |of: fn(&Corner) -> [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|at| three.iter().map(|corner| of(corner)[at]).sum::<f32>() / 3.0)
        };
        let (middle, normal) = (mean(|corner| corner.place), mean(|corner| corner.normal));
        let far = |to: &u32| {
            let other = &corners[*to as usize];
            let way: [f32; 3] = std::array::from_fn(|at| other.place[at] - middle[at]);
            // What faces the other way is another side of the thing.
            if dot(other.normal, normal) > 0.0 {
                dot(way, way)
            } else {
                f32::MAX
            }
        };
        let near = (0..left.len()).min_by(|a, b| far(&left[*a]).total_cmp(&far(&left[*b])))?;
        Some((
            near,
            size(three.map(|corner| corner.place)),
            mean(|corner| corner.color),
        ))
    };
    let parts: Vec<_> = all
        .as_chunks::<3>()
        .0
        .par_iter()
        .filter_map(nearest)
        .collect();
    let mut sums = vec![([0.0; 3], 0.0); left.len()];
    for (at, area, color) in parts {
        let (sum, all): &mut ([f32; 3], f32) = &mut sums[at];
        *sum = std::array::from_fn(|at| sum[at] + color[at] * area);
        *all += area;
    }
    let sums = left
        .into_iter()
        .zip(sums)
        .filter(|(_, (_, area))| *area > 0.0);
    sums.map(|(corner, (sum, area))| (corner, sum.map(|part| part / area)))
        .collect()
}

/// The area of a triangle.
fn size([a, b, c]: [[f32; 3]; 3]) -> f32 {
    let from = |to: [f32; 3]| -> [f32; 3] { std::array::from_fn(|at| to[at] - a[at]) };
    let ([x, y, z], [u, v, w]) = (from(b), from(c));
    let cross = [y * w - z * v, z * u - x * w, x * v - y * u];
    cross.iter().map(|part| part * part).sum::<f32>().sqrt() / 2.0
}
