//! What the shader of a terrain reads: its heights, its slopes, and the pictures of its surfaces in one array each, with
//! smaller versions for far away.

use std::path::Path;
use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use half::f16;
use image::{DynamicImage, RgbaImage, imageops::FilterType};
use rayon::prelude::*;

use super::LAYERS;
use super::field::Field;
use crate::material::{MaterialFile, Slot};

/// Pixels to a side that a surface's pictures have at most; larger ones are made smaller.
const LARGEST: u32 = 2048;

/// What the bytes of a picture stand for, and so what is between two of them.
#[derive(Clone, Copy)]
enum Meaning {
    /// A colour, as screens have it; the fourth is a plain number.
    Color,
    /// The direction (x, y, z) of a normal map.
    Direction,
    Number,
}

static LINEAR: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|byte| Color::srgb_u8(byte as u8, 0, 0).to_linear().red));

impl Meaning {
    fn mean(self, texels: [[u8; 4]; 4]) -> [u8; 4] {
        let sum = |read: fn(u8) -> f32| {
            let texels = texels.map(|texel| Vec4::from(texel.map(read)));
            texels.iter().sum::<Vec4>() / 4.0
        };
        let plain = sum(f32::from);
        let bytes = |mean: Vec4| mean.to_array().map(|part| part.round() as u8);
        match self {
            Self::Number => bytes(plain),
            Self::Direction => {
                let direction = plain.truncate() / 127.5 - 1.0;
                let direction = direction.try_normalize().unwrap_or(Vec3::Z);
                bytes(((direction + 1.0) * 127.5).extend(plain.w))
            }
            Self::Color => {
                let [red, green, blue, _] = sum(|byte| LINEAR[byte as usize]).to_array();
                let color = LinearRgba::rgb(red, green, blue);
                let [red, green, blue, _] = Srgba::from(color).to_u8_array();
                [red, green, blue, plain.w.round() as u8]
            }
        }
    }
}

/// A square picture whose side is a power of two, followed by its smaller versions, each half as wide.
fn with_smaller(picture: RgbaImage, meaning: Meaning) -> Vec<u8> {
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
                meaning.mean(four.map(|at| last[at]))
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

/// The pictures of all surfaces in one, a layer each: the colours with the roughness as their alpha, and the normals with
/// the occlusion.
pub fn of_layers(layers: &[MaterialFile], assets: &Path) -> Result<[Image; 2], String> {
    let read = |file: &str| match file {
        "" => Ok(None),
        file => open(&assets.join(file)).map(|picture| Some(picture.into_rgba8())),
    };
    let mut read_layers = Vec::new();
    for layer in layers {
        let drawn = |slot: Slot| {
            if !slot.is_in(&layer.pictures) {
                return Ok(None);
            }
            let sources = slot.sources(&layer.pictures).into_iter().map(read);
            let sources = sources.collect::<Result<_, String>>()?;
            Ok::<_, String>(Some(slot.draw(slot.number(layer), sources)))
        };
        let mut normal = drawn(Slot::Normal)?;
        if layer.directx {
            let texels = normal.iter_mut().flat_map(RgbaImage::pixels_mut);
            texels.for_each(|texel| texel.0[1] = 255 - texel.0[1]);
        }
        read_layers.push([drawn(Slot::Color)?, normal, drawn(Slot::Packed)?]);
    }
    // All layers of one array have one size.
    let widest = |kinds: &[usize]| {
        let all = read_layers
            .iter()
            .flat_map(|layer| kinds.iter().map(|kind| &layer[*kind]));
        let widest = all.flatten().map(RgbaImage::width).max().unwrap_or(1);
        widest.next_power_of_two().min(LARGEST)
    };
    let fitted = |picture: &Option<RgbaImage>, side: u32, without: [u8; 4]| match picture {
        Some(picture) if picture.dimensions() == (side, side) => picture.clone(),
        Some(picture) => image::imageops::resize(picture, side, side, FilterType::Triangle),
        None => RgbaImage::from_pixel(side, side, image::Rgba(without)),
    };
    let (side, side_of_normals) = (widest(&[0, 2]), widest(&[1, 2]));
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    for [color, normal, packed] in &read_layers {
        let mut color = fitted(color, side, [255; 4]);
        let mut normal = fitted(normal, side_of_normals, [128, 128, 255, 255]);
        // Of what is packed, green is the roughness and red the occlusion.
        for (picture, part) in [(&mut color, 1), (&mut normal, 0)] {
            let packed = fitted(packed, picture.width(), [255; 4]);
            for (texel, packed) in picture.pixels_mut().zip(packed.pixels()) {
                texel.0[3] = packed.0[part];
            }
        }
        colors.extend(with_smaller(color, Meaning::Color));
        normals.extend(with_smaller(normal, Meaning::Direction));
    }
    let array = |side: u32, texels: Vec<u8>, format: TextureFormat| {
        let mut array = picture(side, layers.len() as u32, versions(side), texels, format);
        array.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            // Ground is mostly seen at a low angle.
            anisotropy_clamp: 16,
            mipmap_filter: ImageFilterMode::Linear,
            ..ImageSamplerDescriptor::linear()
        });
        array.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        });
        array
    };
    Ok([
        array(side, colors, TextureFormat::Rgba8UnormSrgb),
        array(side_of_normals, normals, TextureFormat::Rgba8Unorm),
    ])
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
    let texels = with_smaller(weights, Meaning::Number);
    let mut weights = picture(side, 1, versions(side), texels, TextureFormat::Rgba8Unorm);
    weights.sampler = ImageSampler::linear();
    weights
}

/// A square of the weights with its smaller versions, to be put over the old.
pub fn weights_from(side: u32, weight: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let square = RgbaImage::from_fn(side, side, |x, z| image::Rgba(weight(x, z)));
    with_smaller(square, Meaning::Number)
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
