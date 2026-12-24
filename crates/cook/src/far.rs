//! What a model is from far away. A figure, which is all that hangs on the same bones, becomes one mesh of few triangles, whose
//! corners have the colours of its pictures, and which only the bones move that matter then: a person of twenty meshes and
//! hundreds of bones costs as much to draw at the horizon as up close otherwise, and in every shadow map again. A model that
//! stands still becomes such a mesh too, for the engine to put into one with all that is around it.

pub mod views;

use std::collections::{BTreeMap, BTreeSet};

use glam::{Mat3, Mat4, Vec3};
use gltf::material::AlphaMode;
use gltf::mesh::Mode;
use image::RgbaImage;
use image::imageops::FilterType;
use meshopt::{SimplifyOptions, VertexDataAdapter};
use rayon::prelude::*;

use crate::hidden::Form;
use crate::mesh::{self, Stream};
pub use views::Views;

/// Triangles that it may have.
const TRIANGLES: usize = 3000;
/// What it has to spare to be worth its place: so many times that.
const WORTH: usize = 2;
/// A bone that has less of all corners than this moves with the one above it.
const LEAST: f32 = 0.004;
/// Of a model that stands still: with more triangles than this it is drawn from its sides too.
const DRAWN: usize = 300;
/// Fewer triangles than this are not worth another mesh.
const LAST: usize = 4;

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

fn linear(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    match value <= 0.04045 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}

fn srgb(value: f32) -> f32 {
    match value <= 0.003_130_8 {
        true => value * 12.92,
        false => 1.055 * value.powf(1.0 / 2.4) - 0.055,
    }
}

/// A picture of the model, small enough that a texel is what a corner stands for, as light is counted.
type Pictures = BTreeMap<usize, Option<RgbaImage>>;

/// What a primitive is painted with.
struct Paint {
    picture: Option<usize>,
    factor: [f32; 4],
    /// Of the picture: moved and made larger.
    offset: [f32; 2],
    scale: [f32; 2],
    /// Less than this is not there.
    cutoff: Option<f32>,
    double_sided: bool,
}

impl Paint {
    /// The colour at a place, and whether there is any.
    fn at(&self, pictures: &Pictures, uv: [f32; 2]) -> [f32; 4] {
        let picture = self.picture.and_then(|picture| pictures[&picture].as_ref());
        let texel = picture.map_or([1.0; 4], |picture| {
            let at = |part: usize, side: u32| {
                let at = (uv[part] * self.scale[part] + self.offset[part]).rem_euclid(1.0);
                ((at * side as f32) as u32).min(side - 1)
            };
            let [r, g, b, a] = picture
                .get_pixel(at(0, picture.width()), at(1, picture.height()))
                .0;
            [linear(r), linear(g), linear(b), f32::from(a) / 255.0]
        });
        let [r, g, b, a] = std::array::from_fn(|part| self.factor[part] * texel[part]);
        let is_there = self.cutoff.is_none_or(|cutoff| a >= cutoff);
        [r, g, b, f32::from(u8::from(is_there))]
    }
}

/// The meshes of a model thrown together.
#[derive(Default)]
struct Heap {
    pictures: Pictures,
    paints: Vec<Paint>,
    corners: Vec<Corner>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
    /// Of each triangle, by its place among the paints.
    painted: Vec<u16>,
    /// Of all surfaces by their areas.
    metallic: f32,
    roughness: f32,
    area: f32,
}

impl Heap {
    /// Adds a primitive as `moved` puts it, if it can be seen from afar. With `has_bones` only one with those.
    fn add(
        &mut self,
        primitive: &gltf::Primitive,
        buffers: &[impl AsRef<[u8]>],
        mut load: impl FnMut(usize) -> Option<RgbaImage>,
        moved: impl Fn([f32; 3], [f32; 3]) -> [[f32; 3]; 2],
        has_bones: bool,
    ) -> Option<()> {
        const SIDE: u32 = 256;
        let material = primitive.material();
        if primitive.mode() != Mode::Triangles || material.alpha_mode() == AlphaMode::Blend {
            return None;
        }
        let reader = primitive.reader(|buffer| Some(buffers.get(buffer.index())?.as_ref()));
        let first = self.corners.len();
        let places: Vec<[f32; 3]> = reader.read_positions()?.collect();
        let all: Vec<u32> = match reader.read_indices() {
            Some(indices) => indices.into_u32().collect(),
            None => (0..places.len() as u32).collect(),
        };
        if all.iter().any(|corner| *corner as usize >= places.len()) {
            return None;
        }
        let mut triangles = all.as_chunks::<3>().0.to_vec();
        let normals = match reader.read_normals() {
            Some(normals) => normals.collect(),
            None => upright(&places, &triangles),
        };
        let mut corners: Vec<Corner> = (places.into_iter().zip(normals))
            .map(|(place, normal)| {
                let [place, normal] = moved(place, normal);
                Corner {
                    place,
                    normal,
                    color: [1.0; 3],
                    ..Corner::default()
                }
            })
            .collect();
        if has_bones {
            let bones = reader.read_joints(0)?.into_u16();
            let bones = bones.zip(reader.read_weights(0)?.into_f32());
            for (corner, (bones, weights)) in corners.iter_mut().zip(bones) {
                (corner.bones, corner.weights) = (bones, weights);
            }
        }
        let mut picture = |pictures: &mut Pictures, index: usize| {
            (pictures.entry(index)).or_insert_with(|| {
                let image = load(index)?;
                let [width, height] = [image.width(), image.height()].map(|side| side.min(SIDE));
                let small = image::imageops::resize(&image, width, height, FilterType::Triangle);
                Some(small)
            });
            index
        };
        let pbr = material.pbr_metallic_roughness();
        let texture = pbr.base_color_texture();
        let by = (texture.as_ref()).and_then(gltf::texture::Info::texture_transform);
        let (offset, scale) = by.map_or(([0.0; 2], [1.0; 2]), |by| (by.offset(), by.scale()));
        let paint = Paint {
            picture: (texture.as_ref())
                .map(|info| picture(&mut self.pictures, info.texture().source().index())),
            factor: pbr.base_color_factor(),
            offset,
            scale,
            cutoff: (material.alpha_mode() == AlphaMode::Mask)
                .then(|| material.alpha_cutoff().unwrap_or(0.5)),
            double_sided: material.double_sided(),
        };
        let mut worked = |factor: f32, channel: usize| {
            let Some(info) = pbr.metallic_roughness_texture() else {
                return factor;
            };
            let index = picture(&mut self.pictures, info.texture().source().index());
            self.pictures[&index].as_ref().map_or(factor, |image| {
                let all = image.pixels().map(|pixel| u64::from(pixel.0[channel]));
                factor * all.sum::<u64>() as f32 / 255.0 / (image.width() * image.height()) as f32
            })
        };
        let metallic = worked(pbr.metallic_factor(), 2);
        let roughness = worked(pbr.roughness_factor(), 1);
        let uvs = texture.and_then(|info| {
            Some(
                reader
                    .read_tex_coords(info.tex_coord())?
                    .into_f32()
                    .collect(),
            )
        });
        let mut uvs: Vec<[f32; 2]> = uvs.unwrap_or_default();
        uvs.resize(corners.len(), [0.0; 2]);
        if let Some(tints) = reader.read_colors(0) {
            for (corner, tint) in corners.iter_mut().zip(tints.into_rgb_f32()) {
                corner.color = tint;
            }
        }
        let area: f32 = (triangles.iter())
            .map(|three| size(three.map(|corner| corners[corner as usize].place)))
            .sum();
        self.metallic += area * metallic;
        self.roughness += area * roughness;
        self.area += area;
        (triangles.as_flattened_mut().iter_mut()).for_each(|corner| *corner += first as u32);
        let own = self.paints.len() as u16;
        self.painted.extend(triangles.iter().map(|_| own));
        self.triangles.append(&mut triangles);
        self.paints.push(paint);
        self.corners.append(&mut corners);
        self.uvs.append(&mut uvs);
        Some(())
    }

    /// The mean colour of a triangle, and how much of it is there.
    fn mean(&self, triangle: usize) -> ([f32; 3], f32) {
        /// Along an edge.
        const STEPS: usize = 6;
        let three = self.triangles[triangle];
        let paint = &self.paints[usize::from(self.painted[triangle])];
        let (mut sum, mut there, mut count) = ([0.0; 3], 0.0, 0.0);
        for a in 0..STEPS {
            for b in 0..STEPS - a {
                let part = |at: usize| (at as f32 + 1.0 / 3.0) / STEPS as f32;
                let shares = [part(a), part(b), 1.0 - part(a) - part(b)];
                let [r, g, b, is_there] = self.at(paint, three, shares);
                sum = std::array::from_fn(|at| sum[at] + [r, g, b][at] * is_there);
                there += is_there;
                count += 1.0;
            }
        }
        (sum.map(|sum| sum / f32::max(there, 1.0)), there / count)
    }

    /// The colour at a place in a triangle, by how near it is to each corner.
    fn at(&self, paint: &Paint, three: [u32; 3], shares: [f32; 3]) -> [f32; 4] {
        let mix = |of: &dyn Fn(usize) -> f32| -> f32 {
            (three.iter().zip(shares))
                .map(|(corner, share)| of(*corner as usize) * share)
                .sum()
        };
        let uv = std::array::from_fn(|at| mix(&|corner| self.uvs[corner][at]));
        let mut color = paint.at(&self.pictures, uv);
        for (at, part) in color.iter_mut().take(3).enumerate() {
            *part *= mix(&|corner| self.corners[corner].color[at]);
        }
        color
    }

    /// Those of its triangles that somebody can see from outside.
    fn seen(&self) -> Option<Vec<usize>> {
        let places = self.corners.iter().map(|corner| corner.place);
        let form = Form::new(places, self.triangles.as_flattened())?;
        let is_seen = |at: &usize| {
            let paint = &self.paints[usize::from(self.painted[*at])];
            form.is_seen(*at as u32, paint.double_sided)
        };
        let all = 0..self.triangles.len();
        Some(all.into_par_iter().filter(is_seen).collect())
    }

    /// Gives each corner the colour of its pictures there.
    fn dip(&mut self) {
        let mut done = vec![false; self.corners.len()];
        for (three, paint) in self.triangles.iter().zip(&self.painted) {
            for corner in three.map(|corner| corner as usize) {
                if !std::mem::replace(&mut done[corner], true) {
                    let paint = &self.paints[usize::from(*paint)];
                    let texel = paint.at(&self.pictures, self.uvs[corner]);
                    let color = &mut self.corners[corner].color;
                    *color = std::array::from_fn(|at| color[at] * texel[at]);
                }
            }
        }
    }

    /// Some of the triangles as fewer, at most `most`: their corners, and how far they are from what they stand for.
    fn fewer(&self, seen: &[usize], most: usize) -> Option<(Vec<u32>, f32)> {
        let places = bytemuck::cast_slice(&self.corners);
        let places = VertexDataAdapter::new(places, size_of::<Corner>(), 0).ok()?;
        let looks: Vec<[f32; 6]> = (self.corners.iter())
            .map(|Corner { normal, color, .. }| {
                let ([x, y, z], [r, g, b]) = (*normal, *color);
                [x, y, z, r, g, b]
            })
            .collect();
        let seen: Vec<u32> = seen.iter().flat_map(|at| self.triangles[*at]).collect();
        let mut error = 0.0;
        let indices = meshopt::simplify_with_attributes_and_locks(
            &seen,
            &places,
            bytemuck::cast_slice(&looks),
            &[0.2, 0.2, 0.2, 0.4, 0.4, 0.4],
            size_of::<[f32; 6]>(),
            // One for each corner, as the C code below reads them even where there are none.
            &vec![false; self.corners.len()],
            most * 3,
            1.0,
            // Pictures no longer lie on it, so it need not keep their borders.
            SimplifyOptions::Permissive | SimplifyOptions::Prune,
            Some(&mut error),
        );
        let error = error * meshopt::simplify_scale(&places);
        (!indices.is_empty()).then_some((indices, error))
    }

    /// What is seen, before `dip`.
    fn parts(&self, seen: &[usize]) -> Vec<Seen> {
        let part = |at: &usize| {
            let (color, share) = self.mean(*at);
            Seen {
                three: self.triangles[*at],
                color,
                share,
            }
        };
        seen.par_iter().map(part).collect()
    }
}

/// The figure that these nodes are, which have the same skin; None if one far form would not save much. `load` reads an image
/// by its index, and `above` is the nearest bone over each bone of the skin.
pub fn figure(
    nodes: &[gltf::Node],
    buffers: &[impl AsRef<[u8]>],
    above: &[Option<usize>],
    load: impl Fn(usize) -> Option<RgbaImage>,
) -> Option<Far> {
    let mut heap = Heap::default();
    for mesh in nodes.iter().filter_map(gltf::Node::mesh) {
        for primitive in mesh.primitives() {
            let stays = |place, normal| [place, normal];
            heap.add(&primitive, buffers, &load, stays, true);
        }
    }
    if heap.triangles.len() < TRIANGLES * WORTH || heap.area <= 0.0 {
        return None;
    }
    let seen = heap.seen()?;
    let parts = heap.parts(&seen);
    heap.dip();
    let (mut indices, error) = heap.fewer(&seen, TRIANGLES)?;
    // What a corner has as its colour was a picture between it and the next.
    let edge = (heap.area / (indices.len() / 3) as f32).sqrt();
    let error = error.max(edge * 0.75);
    for (corner, color) in blend(&heap.corners, &parts, &indices) {
        heap.corners[corner as usize].color = color;
    }

    let corners = &mut heap.corners;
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
    for corner in corners.iter_mut() {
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
        metallic: heap.metallic / heap.area,
        roughness: heap.roughness / heap.area,
        double_sided: heap.paints.iter().any(|paint| paint.double_sided),
        error,
    })
}

/// A model that stands still, as its first scene or another has it: some meshes, the finest first, each with how far it is
/// from the model.
pub struct Still {
    pub levels: Vec<Simple>,
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// From four sides, for one of many leaves or many triangles.
    pub views: Option<Views>,
    /// Most of it is leaves, which only the views show well.
    pub is_leafy: bool,
}

pub struct Simple {
    pub places: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// As light is counted.
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub error: f32,
}

/// The nodes of a scene that have a mesh and no bones, and where each is.
fn standing<'a>(scene: &gltf::Scene<'a>) -> Vec<(gltf::Node<'a>, Mat4)> {
    let mut found = Vec::new();
    let mut next: Vec<_> = (scene.nodes())
        .map(|node| (node, Mat4::IDENTITY, 0))
        .collect();
    while let Some((node, above, depth)) = next.pop() {
        /// A broken file may have a node below itself.
        const DEEPEST: usize = 1000;
        let place = above * Mat4::from_cols_array_2d(&node.transform().matrix());
        if depth < DEEPEST {
            next.extend(node.children().map(|child| (child, place, depth + 1)));
        }
        if node.mesh().is_some() && node.skin().is_none() {
            found.push((node, place));
        }
    }
    found
}

/// None for a scene that has nothing of the kind.
pub fn still(
    scene: &gltf::Scene,
    buffers: &[impl AsRef<[u8]>],
    load: impl Fn(usize) -> Option<RgbaImage>,
) -> Option<Still> {
    let mut heap = Heap::default();
    for (node, place) in standing(scene) {
        let turn = Mat3::from_mat4(place).inverse().transpose();
        let moved = |at: [f32; 3], normal: [f32; 3]| {
            let normal = (turn * Vec3::from(normal)).normalize_or(Vec3::Y);
            [place.transform_point3(at.into()), normal].map(|of| of.to_array())
        };
        for primitive in node.mesh()?.primitives() {
            let from = heap.triangles.len();
            heap.add(&primitive, buffers, &load, moved, false);
            // One that is mirrored shows its other side.
            if place.determinant() < 0.0 {
                heap.triangles[from..]
                    .iter_mut()
                    .for_each(|three| three.swap(0, 1));
            }
        }
    }
    let around = |pick: fn(Vec3, Vec3) -> Vec3| {
        let corners = heap.triangles.as_flattened().iter();
        let places = corners.map(|corner| Vec3::from(heap.corners[*corner as usize].place));
        places.reduce(pick)
    };
    let (low, high) = (around(Vec3::min)?, around(Vec3::max)?);
    let is_cut = |at: usize| (heap.paints[usize::from(heap.painted[at])].cutoff).is_some();
    let cut: f32 = (0..heap.triangles.len())
        .filter(|at| is_cut(*at))
        .map(|at| size(heap.triangles[at].map(|corner| heap.corners[corner as usize].place)))
        .sum();
    let is_leafy = cut > heap.area / 2.0;
    let views = (is_leafy || heap.triangles.len() > DRAWN).then(|| Views::draw(&heap, low, high));
    // A leaf that is hardly there would be a whole triangle.
    let seen = heap.seen()?;
    let parts: Vec<(usize, Seen)> = (seen.iter().copied().zip(heap.parts(&seen)))
        .filter(|(_, part)| part.share >= 0.5)
        .collect();
    let (seen, parts): (Vec<usize>, Vec<Seen>) = parts.into_iter().unzip();
    heap.dip();
    let mut levels: Vec<Simple> = Vec::new();
    let mut most = TRIANGLES.min(seen.len());
    while most >= LAST {
        let Some((indices, error)) = heap.fewer(&seen, most) else {
            break;
        };
        let last = (levels.last()).map_or(usize::MAX, |last| last.indices.len());
        // It does not get simpler than that.
        if indices.len() >= last {
            break;
        }
        let colors: BTreeMap<u32, [f32; 3]> =
            blend(&heap.corners, &parts, &indices).into_iter().collect();
        let used: Vec<u32> = BTreeSet::from_iter(indices.iter().copied())
            .into_iter()
            .collect();
        let corner = |at: &u32| &heap.corners[*at as usize];
        levels.push(Simple {
            places: used.iter().map(|at| corner(at).place).collect(),
            normals: used.iter().map(|at| corner(at).normal).collect(),
            colors: (used.iter())
                .map(|at| colors.get(at).copied().unwrap_or(corner(at).color))
                .collect(),
            indices: (indices.iter())
                .map(|at| used.binary_search(at).expect("it is one of them") as u32)
                .collect(),
            error,
        });
        most = indices.len() / 9;
    }
    (!levels.is_empty() || views.is_some()).then_some(Still {
        levels,
        low: low.to_array(),
        high: high.to_array(),
        views,
        is_leafy,
    })
}

/// A triangle that is seen: its mean colour, and how much of it is there.
struct Seen {
    three: [u32; 3],
    color: [f32; 3],
    share: f32,
}

/// The colours of those corners that are left: what lies around each, by its area. A corner's own is that of a point, and
/// laces have more of them than a shoe.
fn blend(corners: &[Corner], parts: &[Seen], left: &[u32]) -> Vec<(u32, [f32; 3])> {
    let left: Vec<u32> = left
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    let nearest = |part: &Seen| {
        let three = part.three.map(|corner| &corners[corner as usize]);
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
            size(three.map(|corner| corner.place)) * part.share,
            part.color,
        ))
    };
    let parts: Vec<_> = parts.par_iter().filter_map(nearest).collect();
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

/// The normals of corners that come without: the mean of the triangles around each, by their areas.
fn upright(places: &[[f32; 3]], triangles: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut normals = vec![Vec3::ZERO; places.len()];
    for three in triangles {
        let [a, b, c] = three.map(|corner| Vec3::from(places[corner as usize]));
        for corner in three {
            normals[*corner as usize] += (b - a).cross(c - a);
        }
    }
    let normals = normals.into_iter();
    normals
        .map(|normal| normal.normalize_or(Vec3::Y).to_array())
        .collect()
}

/// The area of a triangle.
fn size([a, b, c]: [[f32; 3]; 3]) -> f32 {
    let from = |to: [f32; 3]| -> [f32; 3] { std::array::from_fn(|at| to[at] - a[at]) };
    let ([x, y, z], [u, v, w]) = (from(b), from(c));
    let cross = [y * w - z * v, z * u - x * w, x * v - y * u];
    cross.iter().map(|part| part * part).sum::<f32>().sqrt() / 2.0
}
