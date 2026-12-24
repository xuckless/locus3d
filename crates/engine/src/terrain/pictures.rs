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

use super::field::Field;
use super::{LAYERS, Layer};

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

/// The pictures of all surfaces in one, a layer each: the colours with the roughness as their alpha, and the normals.
pub fn of_layers(layers: &[Layer], assets: &Path) -> Result<[Image; 2], String> {
    let read = |file: &str| match file {
        "" => Ok(None),
        file => open(&assets.join(file)).map(Some),
    };
    let mut read_layers = Vec::new();
    for layer in layers {
        read_layers.push([
            read(&layer.color)?,
            read(&layer.normal)?,
            read(&layer.roughness)?,
        ]);
    }
    // All layers of one array have one size.
    let widest = |kinds: &[usize]| {
        let all = read_layers
            .iter()
            .flat_map(|layer| kinds.iter().map(|kind| &layer[*kind]));
        let widest = all.flatten().map(DynamicImage::width).max().unwrap_or(1);
        widest.next_power_of_two().min(LARGEST)
    };
    let fitted = |picture: &Option<DynamicImage>, side: u32, without: [u8; 4]| match picture {
        Some(picture) if (picture.width(), picture.height()) == (side, side) => picture.to_rgba8(),
        Some(picture) => (picture.resize_exact(side, side, FilterType::Triangle)).to_rgba8(),
        None => RgbaImage::from_pixel(side, side, image::Rgba(without)),
    };
    let (side, side_of_normals) = (widest(&[0, 2]), widest(&[1]));
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    for [color, normal, roughness] in &read_layers {
        let mut color = fitted(color, side, [255; 4]);
        let roughness = fitted(roughness, side, [255; 4]);
        for (color, roughness) in color.pixels_mut().zip(roughness.pixels()) {
            color.0[3] = roughness.0[0];
        }
        colors.extend(with_smaller(color, Meaning::Color));
        let normal = fitted(normal, side_of_normals, [128, 128, 255, 255]);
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
pub fn of_weights(file: &str, assets: &Path) -> Result<Image, String> {
    let mut weights = match file {
        "" => RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 0])),
        file => {
            let picture = open(&assets.join(file))?;
            let has_alpha = picture.color().has_alpha();
            let side = picture.width().max(picture.height());
            if picture.width() != picture.height() {
                return Err(format!("{file}: weights are a square picture"));
            }
            let side = side.next_power_of_two();
            let mut weights = match picture.width() == side {
                true => picture.to_rgba8(),
                false => picture
                    .resize_exact(side, side, FilterType::Triangle)
                    .to_rgba8(),
            };
            if !has_alpha {
                weights.pixels_mut().for_each(|weight| weight.0[3] = 0);
            }
            weights
        }
    };
    // Where nothing is said it is the first.
    for weight in weights.pixels_mut().filter(|weight| weight.0 == [0; 4]) {
        weight.0[0] = 255;
    }
    let side = weights.width();
    let texels = with_smaller(weights, Meaning::Number);
    let mut weights = picture(side, 1, versions(side), texels, TextureFormat::Rgba8Unorm);
    weights.sampler = ImageSampler::linear();
    Ok(weights)
}

/// The heights, one number a texel.
pub fn of_heights(field: &Field) -> Image {
    let side = field.cells + 1;
    let heights: Vec<f32> = (0..side * side)
        .into_par_iter()
        .map(|index| field.height((index % side) as i32, (index / side) as i32))
        .collect();
    let texels = bytemuck::cast_slice(&heights).to_vec();
    picture(side, 1, 1, texels, TextureFormat::R32Float)
}

/// How much the ground rises a metre along X and Z, where the heights are, with smaller versions. Slopes and not
/// directions, as the mean of slopes is the slope of the whole.
pub fn of_slopes(field: &Field) -> Image {
    let cells = field.cells as i32;
    let step = field.step();
    let mut side = cells as usize + 1;
    let mut last: Vec<Vec2> = (0..side * side)
        .into_par_iter()
        .map(|index| {
            let (x, z) = ((index % side) as i32, (index / side) as i32);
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
    let mut levels = 0;
    loop {
        let halves: Vec<[f16; 2]> = (last.par_iter())
            .map(|slope| slope.to_array().map(f16::from_f32))
            .collect();
        texels.extend_from_slice(bytemuck::cast_slice(&halves));
        levels += 1;
        if side == 1 {
            break;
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
    let side = field.cells + 1;
    let mut slopes = picture(side, 1, levels, texels, TextureFormat::Rg16Float);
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
