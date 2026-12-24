//! Textures: from a PNG or JPEG to blocks that the GPU reads as they are, with all their mips, as KTX2.

use ctt::encoders::Encoder;
use ctt::encoders::astcenc::AstcencSettings;
use ctt::encoders::bc7f::Bc7fSettings;
use ctt::{
    AlphaMode, ColorSpace, Container, ConvertSettings, FormatDesc, Image, ImageRef, Quality,
    Surface, SurfaceRef, TargetFormat, TextureKind,
};
use image::RgbaImage;
use serde_json::Value;

use crate::glb::{list, number};

/// How textures are compressed. All GPUs of a kind have one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Desktops.
    Bc7,
    /// Phones.
    Astc,
}

#[derive(Debug)]
pub struct Recipe {
    pub name: &'static str,
    colour: ctt::Format,
    data: ctt::Format,
    encoder: Encoder,
    quality: Quality,
}

/// Both have blocks of 4 by 4 texels in 16 bytes. ASTC has larger ones too, but wgpu takes only textures whose sides are
/// multiples of a block's, and few are of 6.
const BLOCK: u32 = 4;

impl Format {
    pub fn recipe(self) -> Recipe {
        match self {
            Self::Bc7 => Recipe {
                name: "bc7",
                colour: ctt::Format::BC7_SRGB_BLOCK,
                data: ctt::Format::BC7_UNORM_BLOCK,
                encoder: Encoder::Bc7f(Bc7fSettings::default()),
                // Hardly slower than the faster ones, and best at normals.
                quality: Quality::Slow,
            },
            Self::Astc => Recipe {
                name: "astc",
                colour: ctt::Format::ASTC_4x4_SRGB_BLOCK,
                data: ctt::Format::ASTC_4x4_UNORM_BLOCK,
                encoder: Encoder::Astcenc(AstcencSettings::default()),
                // The next takes three times as long for 0.2 dB.
                quality: Quality::VeryFast,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    /// Seen, and stored in sRGB.
    Colour {
        /// Where a cutout's edge is: from which alpha on it is there.
        cutoff: Option<f32>,
    },
    /// Numbers.
    Data,
    /// Of which red says how much of the light from all sides gets there, to be taken so strongly.
    Occlusion { strength: f32 },
    /// Directions, of length 1, to be leant so many times as far.
    Normal { scale: f32 },
}

/// Where in a material a texture stands that is not a colour. Bevy's loader has the same list. The numbers are glTF's own if
/// the material has none; Bevy leaves them out, so they are worked into the texture.
const ROLES: [(&str, Role); 8] = [
    ("/normalTexture", Role::Normal { scale: 1.0 }),
    ("/occlusionTexture", Role::Occlusion { strength: 1.0 }),
    ("/pbrMetallicRoughness/metallicRoughnessTexture", Role::Data),
    (
        "/extensions/KHR_materials_anisotropy/anisotropyTexture",
        Role::Data,
    ),
    (
        "/extensions/KHR_materials_volume/thicknessTexture",
        Role::Data,
    ),
    (
        "/extensions/KHR_materials_clearcoat/clearcoatTexture",
        Role::Data,
    ),
    (
        "/extensions/KHR_materials_clearcoat/clearcoatRoughnessTexture",
        Role::Data,
    ),
    (
        "/extensions/KHR_materials_clearcoat/clearcoatNormalTexture",
        Role::Normal { scale: 1.0 },
    ),
];

impl Role {
    /// The same as strong as a material has it.
    fn with(self, used: &Value) -> Self {
        let number = |name: &str, usual: f32| (used[name].as_f64()).map_or(usual, |it| it as f32);
        match self {
            Self::Normal { scale } => Self::Normal {
                scale: number("scale", scale),
            },
            Self::Occlusion { strength } => Self::Occlusion {
                strength: number("strength", strength),
            },
            role => role,
        }
    }
}

/// Gives materials that use one texture for the same, but not as strongly, a texture each.
pub fn split(json: &mut Value) {
    let mut all = list(&json["textures"]).to_vec();
    let mut uses: Vec<(usize, Role, usize)> = Vec::new();
    for material in (json.get_mut("materials"))
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        for (place, role) in ROLES {
            let Some(used) = material.pointer_mut(place) else {
                continue;
            };
            let role = role.with(used);
            let index = number(&used["index"]);
            let same =
                |other: Role| std::mem::discriminant(&other) == std::mem::discriminant(&role);
            let mut others = uses
                .iter()
                .filter(|(of, other, _)| *of == index && same(*other));
            let known = others.clone().find(|(_, other, _)| *other == role);
            let own = match (known, others.next()) {
                (Some((.., own)), _) => *own,
                (None, None) => index,
                (None, Some(_)) => {
                    all.push(all[index].clone());
                    all.len() - 1
                }
            };
            uses.push((index, role, own));
            used["index"] = own.into();
        }
    }
    if !all.is_empty() {
        json["textures"] = all.into();
    }
}

/// What the materials use a texture for.
pub fn role(materials: &Value, texture: usize) -> Role {
    let materials = || materials.as_array().into_iter().flatten();
    let is_at = |material: &Value, place: &str| {
        (material.pointer(place)).is_some_and(|used| used["index"] == texture)
    };
    let mut roles = materials().flat_map(|material| {
        let mut rows = ROLES.iter();
        let (place, role) = rows.find(|(place, _)| is_at(material, place))?;
        let used = &material.pointer(place)?;
        Some(role.with(used))
    });
    if let Some(role) = roles.next() {
        return role;
    }
    let mut cutouts = materials().filter(|material| {
        material["alphaMode"] == "MASK" && is_at(material, "/pbrMetallicRoughness/baseColorTexture")
    });
    Role::Colour {
        cutoff: cutouts.next().and_then(|material| {
            let factor = &material["pbrMetallicRoughness"]["baseColorFactor"][3];
            let cutoff = material["alphaCutoff"].as_f64().unwrap_or(0.5);
            let cutoff = (cutoff / factor.as_f64().unwrap_or(1.0)) as f32;
            (cutoff > 0.0 && cutoff <= 1.0).then_some(cutoff)
        }),
    }
}

/// A picture with all its mips as KTX2. Without a format its texels stay as they are.
pub fn cook(mut image: RgbaImage, role: Role, format: Option<Format>) -> Result<Vec<u8>, String> {
    let (width, height) = image.dimensions();
    match role {
        // At a scale of 1 only what is painted between the islands, which is no direction.
        Role::Normal { scale } => {
            let texels = image.pixels_mut();
            (texels.filter(|texel| scale != 1.0 || texel.0[2] < 128))
                .for_each(|texel| texel.0 = normal(texel.0, scale));
        }
        Role::Occlusion { strength } if strength != 1.0 => {
            for texel in image.pixels_mut() {
                texel.0[0] = (255.0 - f32::from(255 - texel.0[0]) * strength).round() as u8;
            }
        }
        _ => {}
    }
    let (raw, color_space) = match role {
        Role::Colour { .. } => (ctt::Format::R8G8B8A8_SRGB, ColorSpace::Srgb),
        Role::Data | Role::Occlusion { .. } | Role::Normal { .. } => {
            (ctt::Format::R8G8B8A8_UNORM, ColorSpace::Linear)
        }
    };
    let mips = |alpha, mipmap_alpha_cutoff| {
        let surface = SurfaceRef {
            data: image.as_raw(),
            width,
            height,
            depth: 1,
            stride: width * 4,
            slice_stride: 0,
        };
        let image = ImageRef {
            surfaces: vec![vec![surface]],
            kind: TextureKind::Texture2D,
            desc: FormatDesc {
                format: raw,
                color_space,
                alpha,
            },
        };
        let settings = ConvertSettings {
            mipmap: true,
            mipmap_alpha_cutoff,
            ..ConvertSettings::default()
        };
        ctt::convert(image, settings).map_err(|error| error.to_string())
    };
    // The channels by themselves: what a texture has where it is transparent may be seen at the edges, or by a material
    // that is opaque.
    let mut chain = mips(AlphaMode::Opaque, None)?;
    match role {
        Role::Colour { cutoff: Some(at) } => {
            // Else leaves grow thin with distance, and vanish.
            let covering = mips(AlphaMode::Straight, Some(at))?;
            for (texel, covering) in texels(&mut chain).zip(texels(&mut covering.clone())) {
                texel[3] = covering[3];
            }
        }
        Role::Normal { .. } => {
            texels(&mut chain).for_each(|texel| *texel = normal(*texel, 1.0));
        }
        Role::Colour { cutoff: None } | Role::Data | Role::Occlusion { .. } => {}
    }
    chain.surfaces[0][0].data = image.into_raw();
    let blocks = width.is_multiple_of(BLOCK) && height.is_multiple_of(BLOCK);
    // Others can't be compressed, and are small as a rule.
    let settings = match format.map(Format::recipe).filter(|_| blocks) {
        Some(recipe) => ConvertSettings {
            format: Some(TargetFormat::Compressed {
                format: match role {
                    Role::Colour { .. } => recipe.colour,
                    _ => recipe.data,
                },
                encoder: recipe.encoder,
            }),
            quality: recipe.quality,
            ..ConvertSettings::default()
        },
        None => ConvertSettings::default(),
    };
    ctt::convert_and_encode(chain.to_ref(), settings, Container::ktx2())
        .map_err(|error| error.to_string())
}

/// Those of all mips.
fn texels(image: &mut Image) -> impl Iterator<Item = &mut [u8; 4]> {
    let levels = image.surfaces.iter_mut().flatten();
    levels.flat_map(|Surface { data, .. }| data.as_chunks_mut().0)
}

/// The mean of several directions is shorter than each, which would dim what is far away.
fn normal([x, y, z, a]: [u8; 4], scale: f32) -> [u8; 4] {
    let [x, y, z] = [x, y, z].map(|axis| f32::from(axis) / 127.5 - 1.0);
    // Into the surface points nothing but the black around the islands, which would lean what is averaged with it.
    if z <= 0.0 {
        return [128, 128, 255, a];
    }
    let axes = [x * scale, y * scale, z];
    let length = axes.iter().map(|axis| axis * axis).sum::<f32>().sqrt();
    let [x, y, z] = axes.map(|axis| ((axis / length.max(0.01) + 1.0) * 127.5).round() as u8);
    [x, y, z, a]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fine bumps are seen from afar as a flat surface, also at the edges of an island that has black around it.
    #[test]
    fn far_mips_of_fine_bumps_are_flat() {
        let size = 64;
        let bumps = RgbaImage::from_fn(size, size, |x, y| {
            let lean = if (x + y) % 4 < 2 { 217 } else { 39 };
            image::Rgba(match x < size / 2 {
                true => [lean, 128, 217, 255],
                false => [0, 0, 0, 255],
            })
        });
        for scale in [1.0, 0.08] {
            let cooked = cook(bumps.clone(), Role::Normal { scale }, None).unwrap();
            let reader = ktx2::Reader::new(&cooked[..]).unwrap();
            let lean = |level: &ktx2::Level| {
                let texels = level.data.as_chunks::<4>().0;
                let of = texels.iter().map(|[x, y, ..]| {
                    let [x, y] = [x, y].map(|axis| f32::from(*axis) / 127.5 - 1.0);
                    x.hypot(y)
                });
                of.fold(0.0, f32::max)
            };
            let levels: Vec<f32> = reader.levels().map(|level| lean(&level)).collect();
            assert_eq!(levels.len(), 7);
            assert!(levels[0] > 0.6 * scale, "{levels:?}");
            assert!(levels[3..].iter().all(|lean| *lean < 0.03), "{levels:?}");
        }
    }
}
