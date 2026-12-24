//! What the shader of a terrain reads: its heights, its slopes, and the pictures of its surfaces in one array each, with
//! smaller versions for far away.

use std::fs;
use std::path::Path;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use half::f16;
use image::{DynamicImage, RgbaImage, imageops::FilterType};
use locus_cook::Role;
use rayon::prelude::*;

use super::LAYERS;
use super::field::Field;
use crate::cooked;
use crate::material::{self, MaterialFile, Slot};
use crate::model::ASSETS;

/// To be raised when something else is made of the same pictures.
const VERSION: u32 = 1;
/// Pixels to a side that a surface's pictures have at most; larger ones are made smaller.
const LARGEST: u32 = 2048;

/// A square picture of numbers whose side is a power of two, followed by its smaller versions, each half as wide.
fn with_smaller(picture: RgbaImage) -> Vec<u8> {
    let mut side = picture.width() as usize;
    let mut last: Vec<[u8; 4]> = bytemuck::cast_slice(&picture.into_raw()).to_vec();
    let mut all = last.clone();
    while side > 1 {
        let half = side / 2;
        last = (0..half * half)
            .into_par_iter()
            .map(|index| {
                let corner = index / half * 2 * side + index % half * 2;
                let four = [corner, corner + 1, corner + side, corner + side + 1];
                let four = four.map(|at| last[at].map(u32::from));
                std::array::from_fn(|part| {
                    let sum: u32 = four.iter().map(|texel| texel[part]).sum();
                    ((sum + 2) / 4) as u8
                })
            })
            .collect();
        all.extend_from_slice(&last);
        side = half;
    }
    bytemuck::cast_slice(&all).to_vec()
}

fn versions(side: u32) -> u32 {
    side.ilog2() + 1
}

pub fn open(path: &Path) -> Result<DynamicImage, String> {
    image::open(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The two pictures of a surface: the colours with the roughness as their alpha, and the normals with the occlusion. Each
/// with the sources that it is made from, what it is where there are none, and which part of `Packed` is its alpha.
const KINDS: [(Slot, [u8; 4], usize); 2] = [
    (Slot::Color, [255; 4], 1),
    (Slot::Normal, [128, 128, 255, 255], 0),
];

/// Those of all surfaces in one, a layer each, compressed if the GPU takes that.
pub fn of_layers(
    layers: &[MaterialFile],
    project: &Path,
    support: CompressedImageFormats,
) -> Result<[Image; 2], String> {
    let assets = project.join(ASSETS);
    let made: Vec<Image> = (KINDS.par_iter())
        .map(|(slot, without, part)| {
            let sources = |layer: &MaterialFile| -> Vec<(Slot, Vec<String>)> {
                ([*slot, Slot::Packed].into_iter())
                    .filter(|slot| slot.is_in(&layer.pictures))
                    .map(|slot| {
                        let files = slot.sources(&layer.pictures).into_iter();
                        (slot, files.map(str::to_owned).collect())
                    })
                    .collect()
            };
            let all: Vec<_> = layers.iter().map(sources).collect();
            // All layers of one array have one size.
            let files = all.iter().flatten().flat_map(|(_, files)| files);
            let mut side = 1;
            for file in files.filter(|file| !file.is_empty()) {
                let size = image::image_dimensions(assets.join(file));
                let (width, _) = size.map_err(|error| format!("{file}: {error}"))?;
                side = side.max(width.next_power_of_two().min(LARGEST));
            }
            let layer = |(layer, sources): (&MaterialFile, &Vec<(Slot, Vec<String>)>)| {
                let look = Look {
                    slot: *slot,
                    without: *without,
                    part: *part,
                    side,
                };
                look.cook(layer, sources, project, support)
            };
            let pictures: Vec<Image> =
                (layers.par_iter().zip(&all).map(layer)).collect::<Result<_, String>>()?;
            Ok(stack(pictures))
        })
        .collect::<Result<_, String>>()?;
    Ok(made.try_into().expect("one of each kind"))
}

/// One layer of an array.
struct Look {
    slot: Slot,
    without: [u8; 4],
    part: usize,
    side: u32,
}

impl Look {
    fn cook(
        &self,
        of: &MaterialFile,
        sources: &[(Slot, Vec<String>)],
        project: &Path,
        support: CompressedImageFormats,
    ) -> Result<Image, String> {
        let Self { slot, side, .. } = *self;
        let assets = project.join(ASSETS);
        let format = cooked::format(support);
        let role = match slot.role(of) {
            // Its alpha is the roughness.
            Role::Colour { .. } => Role::Colour { cutoff: None },
            role => role,
        };
        let numbers: Vec<f32> = sources.iter().map(|(slot, _)| slot.number(of)).collect();
        let cooker = locus_cook::VERSION;
        let how = format!(
            "{VERSION} {cooker} {format:?} {role:?} {numbers:?} {sources:?} {} {side}",
            of.directx
        );
        let mut hash = blake3::Hasher::new();
        hash.update(how.as_bytes());
        let files = || sources.iter().flat_map(|(_, files)| files);
        for file in files().filter(|file| !file.is_empty()) {
            let bytes = fs::read(assets.join(file)).map_err(|error| format!("{file}: {error}"))?;
            hash.update(blake3::hash(&bytes).as_bytes());
        }
        // Beside what is cooked of its first picture, so that it goes with that.
        let first = files().find(|file| !file.is_empty());
        let kind = format!("ground-{slot:?}-{side}-");
        let shelf = Option::zip(format, first).map(|(format, first)| {
            locus_cook::kitchen(project, format)
                .join(ASSETS)
                .join(first)
        });
        let name = format!("{kind}{}.ktx2", &hash.finalize().to_hex()[..32]);
        let place = shelf.as_ref().map(|shelf| shelf.join(&name));
        let make = || {
            let picture = self.draw(of, sources, &assets)?;
            locus_cook::cook_picture(picture, role, format)
        };
        let (bytes, is_new) = material::kept(place.as_deref(), make)?;
        if let (Some(shelf), true) = (&shelf, is_new) {
            material::forget_others(shelf, |file| {
                let other = file.file_name().and_then(|name| name.to_str());
                other.is_none_or(|other| other == name || !other.starts_with(&kind))
            });
        }
        material::open_cooked(&bytes, place.as_deref(), support, slot == Slot::Color)
    }

    fn draw(
        &self,
        of: &MaterialFile,
        sources: &[(Slot, Vec<String>)],
        assets: &Path,
    ) -> Result<RgbaImage, String> {
        let side = self.side;
        let drawn = |wanted: Slot| {
            let Some((slot, files)) = sources.iter().find(|(slot, _)| *slot == wanted) else {
                return Ok(None);
            };
            let read = |file: &String| match &**file {
                "" => Ok(None),
                file => open(&assets.join(file)).map(|picture| Some(picture.into_rgba8())),
            };
            let read = files.iter().map(read).collect::<Result<_, String>>()?;
            let picture = slot.draw(slot.number(of), read);
            Ok::<_, String>(Some(match picture.dimensions() == (side, side) {
                true => picture,
                false => image::imageops::resize(&picture, side, side, FilterType::Triangle),
            }))
        };
        let mut picture = (drawn(self.slot)?)
            .unwrap_or_else(|| RgbaImage::from_pixel(side, side, image::Rgba(self.without)));
        let packed = drawn(Slot::Packed)?;
        if self.slot == Slot::Normal && of.directx {
            (picture.pixels_mut()).for_each(|texel| texel.0[1] = 255 - texel.0[1]);
        }
        match packed {
            Some(packed) => {
                for (texel, packed) in picture.pixels_mut().zip(packed.pixels()) {
                    texel.0[3] = packed.0[self.part];
                }
            }
            None => (picture.pixels_mut()).for_each(|texel| texel.0[3] = 255),
        }
        Ok(picture)
    }
}

/// Pictures of one size as one with so many layers.
fn stack(mut pictures: Vec<Image>) -> Image {
    let layers = pictures.len() as u32;
    let texels = |picture: &mut Image| picture.data.take().expect("just read");
    let all = pictures.iter_mut().flat_map(texels).collect();
    let mut array = pictures.swap_remove(0);
    array.data = Some(all);
    array.data_order = TextureDataOrder::LayerMajor;
    array.texture_descriptor.size.depth_or_array_layers = layers;
    array.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    array
}

/// How much of each surface there is where: red, green, blue and alpha are the first to the fourth. A picture without alpha
/// has nothing of the fourth.
pub fn read_weights(file: &str, assets: &Path) -> Result<RgbaImage, String> {
    let picture = open(&assets.join(file))?;
    if picture.width() != picture.height() {
        return Err(format!("{file}: weights are a square picture"));
    }
    let side = picture.width().next_power_of_two();
    let has_alpha = picture.color().has_alpha();
    let mut weights = match picture.width() == side {
        true => picture.into_rgba8(),
        false => picture
            .resize_exact(side, side, FilterType::Triangle)
            .into_rgba8(),
    };
    for weight in weights.pixels_mut() {
        if !has_alpha {
            weight.0[3] = 0;
        }
        // Where nothing is said it is the first.
        if weight.0 == [0; 4] {
            weight.0[0] = 255;
        }
    }
    Ok(weights)
}

pub fn of_weights(weights: RgbaImage) -> Image {
    let side = weights.width();
    let texels = with_smaller(weights);
    let mut weights = picture(side, 1, versions(side), texels, TextureFormat::Rgba8Unorm);
    weights.sampler = ImageSampler::linear();
    weights
}

/// A square of the weights with its smaller versions, to be put over the old.
pub fn weights_from(side: u32, weight: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let square = RgbaImage::from_fn(side, side, |x, z| image::Rgba(weight(x, z)));
    with_smaller(square)
}

/// The heights of a square from there on, one number a texel.
pub fn heights_from(field: &Field, from: UVec2, side: u32) -> Vec<u8> {
    let heights: Vec<f32> = (0..side * side)
        .into_par_iter()
        .map(|index| {
            let at = from + uvec2(index % side, index / side);
            field.height(at.x as i32, at.y as i32)
        })
        .collect();
    bytemuck::cast_slice(&heights).to_vec()
}

pub fn of_heights(field: &Field) -> Image {
    let side = field.cells + 1;
    let texels = heights_from(field, UVec2::ZERO, side);
    picture(side, 1, 1, texels, TextureFormat::R32Float)
}

/// How much the ground rises a metre along X and Z, in a square from there on, where the heights are, with smaller
/// versions. Slopes and not directions, as the mean of slopes is the slope of the whole.
pub fn slopes_from(field: &Field, from: UVec2, side: u32) -> Vec<u8> {
    let cells = field.cells as i32;
    let step = field.step();
    let mut side = side as usize;
    let mut last: Vec<Vec2> = (0..side * side)
        .into_par_iter()
        .map(|index| {
            let IVec2 { x, y: z } =
                from.as_ivec2() + ivec2((index % side) as i32, (index / side) as i32);
            let rise = vec2(
                field.height(x + 1, z) - field.height(x - 1, z),
                field.height(x, z + 1) - field.height(x, z - 1),
            );
            // At the border there is only one side.
            let steps = [x, z].map(|at| if at == 0 || at == cells { 1.0 } else { 2.0 });
            rise / (step * Vec2::from(steps))
        })
        .collect();
    let mut texels: Vec<u8> = Vec::new();
    loop {
        let halves: Vec<[f16; 2]> = (last.par_iter())
            .map(|slope| slope.to_array().map(f16::from_f32))
            .collect();
        texels.extend_from_slice(bytemuck::cast_slice(&halves));
        if side == 1 {
            return texels;
        }
        let half = side / 2;
        last = (0..half * half)
            .into_par_iter()
            .map(|index| {
                let corner = index / half * 2 * side + index % half * 2;
                let four = [corner, corner + 1, corner + side, corner + side + 1];
                four.map(|at| last[at]).iter().sum::<Vec2>() / 4.0
            })
            .collect();
        side = half;
    }
}

pub fn of_slopes(field: &Field) -> Image {
    let side = field.cells + 1;
    let texels = slopes_from(field, UVec2::ZERO, side);
    let mut slopes = picture(side, 1, versions(side), texels, TextureFormat::Rg16Float);
    slopes.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::linear()
    });
    slopes
}

fn picture(side: u32, layers: u32, versions: u32, texels: Vec<u8>, format: TextureFormat) -> Image {
    // Only for the renderer: these are large, and the field has what else is asked for.
    let mut picture = Image::new_uninit(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    picture.texture_descriptor.mip_level_count = versions;
    picture.data = Some(texels);
    picture
}

const _: () = assert!(LAYERS == 4, "a texel has four numbers");
