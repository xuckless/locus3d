//! Materials: files of the project that say what a surface is like, by pictures and by numbers. A `Shape` or the parts of a
//! `Model` name one. Files are read and worked up beside the game, and a change of one shows by itself.
//!
//! What the GPU gets is made by the cooker and kept in the project's `.locus`, as with the pictures of models.

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bevy::asset::{AssetEventSystems, RenderAssetUsages};
use bevy::color::Alpha as _;
use bevy::gltf::GltfMaterialName;
use bevy::image::{
    CompressedImageFormatSupport, CompressedImageFormats, ImageAddressMode, ImageFilterMode,
    ImageFormat, ImageSampler, ImageSamplerDescriptor, ImageType,
};
use bevy::math::Affine2;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::render::erased_render_asset::prepare_erased_assets;
use bevy::render::render_asset::prepare_assets;
use bevy::render::texture::GpuImage;
use bevy::render::{Render, RenderApp};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use locus_cook::{Did, Format, Report, Role};
use locus_protocol::{
    CommandError, Components, Id, Level, Materials as Listed, Reply, ScriptError,
};
use rayon::prelude::*;
use serde_json::{Value, json};

use crate::author::{self, close};
use crate::cooked;
use crate::edit::{self, Gesture, State};
use crate::graph::{self, misread, told};
use crate::ids::{Ids, SceneId};
use crate::instance::{self, Inner, Stamp, Templates, stamp};
use crate::levels::{Far, Levels};
use crate::model::first_mesh;
use crate::model::{self, ASSETS, Looks, Model, Part};
use crate::scene::{file_error, write_whole};
use crate::schema::schema;
use crate::script::{Project, inside};
use crate::terrain::GroundMaterial;
use crate::terrain::{Terrain, scatter};
use crate::{execute, server, shape};

/// What the files are called, so that they are told from other JSON.
pub const ENDING: &str = ".material.json";
const PICTURES: [&str; 3] = [".png", ".jpg", ".jpeg"];
/// To be raised when something else is made of the same pictures.
const VERSION: u32 = 1;

/// What an entity is made of, by a material file of the project. It takes the place of a Shape's `Surface`. On a Model it
/// takes the place of what the model's file says, for all of it; on a node of one, for that node and those below it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Material {
    /// Its path in `assets/`, such as "materials/brick.material.json".
    pub file: String,
    /// For a Model: other files for some of its materials, by the names that the model's file has for them.
    pub named: BTreeMap<String, String>,
}

/// What a material file holds. All of it may be left out.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct MaterialFile {
    pub pictures: Pictures,
    /// Times the picture, if there is one. So are the next three; left out, they are what the picture says and, without
    /// one, no metal, roughness 0.5 and no light.
    pub base_color: Color,
    #[reflect(@0.0..=1.0_f32)]
    pub metallic: Option<f32>,
    #[reflect(@0.0..=1.0_f32)]
    pub roughness: Option<f32>,
    pub emissive: Option<LinearRgba>,
    /// How strong the normal picture is; with 0 it is flat.
    pub bumps: f32,
    /// The normal picture is one for DirectX: its green is down.
    pub directx: bool,
    /// How much the occlusion picture darkens, from 0 to 1.
    #[reflect(@0.0..=1.0_f32)]
    pub occlusion: f32,
    /// How deep black is in the height picture, as a part of a picture's width.
    #[reflect(@0.0..=1.0_f32)]
    pub depth: f32,
    /// How large a picture is, along its width and height: in metres on a Shape; on a Model as a part of what its own file
    /// lays out, where 1 is as it was made.
    pub tile: Vec2,
    /// How far the pictures are moved, to the right and down, in the measure of `tile`.
    pub offset: Vec2,
    /// How far they are turned, in degrees against the clock.
    pub turn: f32,
    pub alpha: Alpha,
    /// It is seen from behind too, as leaves and cloth are.
    pub both_sides: bool,
}

/// PNG or JPEG files in `assets/`, by their path there, or nothing.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Pictures {
    /// Its alpha counts when the material is not `Opaque`.
    pub color: String,
    /// Green is up, as Blender and glTF have it, or down with `directx`.
    pub normal: String,
    /// Occlusion, roughness and metallic in one: red, green and blue. Those that follow go before it.
    pub packed: String,
    pub occlusion: String,
    pub roughness: String,
    pub metallic: String,
    pub emission: String,
    /// White is high, at the surface itself.
    pub height: String,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Alpha {
    #[default]
    Opaque,
    /// It is there where its alpha is at least this, and nowhere else.
    CutOut(f32),
    /// As far as its alpha says.
    SeeThrough,
}

impl Default for MaterialFile {
    fn default() -> Self {
        Self {
            pictures: Pictures::default(),
            base_color: Color::srgb(1.0, 1.0, 1.0),
            metallic: None,
            roughness: None,
            emissive: None,
            bumps: 1.0,
            directx: false,
            occlusion: 1.0,
            depth: 0.02,
            tile: Vec2::ONE,
            offset: Vec2::ZERO,
            turn: 0.0,
            alpha: Alpha::Opaque,
            both_sides: false,
        }
    }
}

/// A picture as the renderer takes it, and as the hash of all that it is made from.
type Made = (Slot, blake3::Hash, Image);

type Work = Task<Result<Vec<Made>, String>>;

/// The pictures that the renderer takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Color,
    Normal,
    /// Occlusion, roughness and metallic.
    Packed,
    Emission,
    Depth,
}

const SLOTS: [Slot; 5] = [
    Slot::Color,
    Slot::Normal,
    Slot::Packed,
    Slot::Emission,
    Slot::Depth,
];

impl Slot {
    /// The files it is made from; those of `Packed` with the colour that each is there for.
    pub fn sources(self, pictures: &Pictures) -> Vec<&str> {
        let Pictures {
            color,
            normal,
            packed,
            occlusion,
            roughness,
            metallic,
            emission,
            height,
        } = pictures;
        match self {
            Self::Color => vec![color],
            Self::Normal => vec![normal],
            Self::Packed => vec![packed, occlusion, roughness, metallic],
            Self::Emission => vec![emission],
            Self::Depth => vec![height],
        }
    }

    pub fn is_in(self, pictures: &Pictures) -> bool {
        self.sources(pictures).iter().any(|file| !file.is_empty())
    }

    /// The usual mistake is here: only what is seen as a colour is stored as one, in sRGB.
    pub fn role(self, of: &MaterialFile) -> Role {
        match self {
            Self::Color => Role::Colour {
                cutoff: match of.alpha {
                    Alpha::CutOut(at) => {
                        Some(at / of.base_color.alpha()).filter(|at| 0.0 < *at && *at <= 1.0)
                    }
                    Alpha::Opaque | Alpha::SeeThrough => None,
                },
            },
            Self::Emission => Role::Colour { cutoff: None },
            Self::Normal => Role::Normal { scale: of.bumps },
            Self::Packed | Self::Depth => Role::Data,
        }
    }

    /// The number that is worked into it.
    pub fn number(self, of: &MaterialFile) -> f32 {
        match self {
            Self::Packed => of.occlusion,
            Self::Color | Self::Normal | Self::Emission | Self::Depth => 1.0,
        }
    }

    /// `read` are the pictures of its `sources`.
    pub fn draw(self, number: f32, mut read: Vec<Option<RgbaImage>>) -> RgbaImage {
        if let Self::Packed = self {
            return pack(number, read);
        }
        let mut picture = read.remove(0).expect("made only when it is there");
        if let Self::Depth = self {
            // Bevy asks how deep it is.
            (picture.pixels_mut()).for_each(|texel| texel.0[0] = 255 - texel.0[0]);
        }
        picture
    }

    fn put(self, material: &mut StandardMaterial, picture: Handle<Image>, of: &MaterialFile) {
        let picture = Some(picture);
        match self {
            Self::Color => material.base_color_texture = picture,
            Self::Normal => material.normal_map_texture = picture,
            Self::Packed => {
                if !of.pictures.packed.is_empty() || !of.pictures.occlusion.is_empty() {
                    material.occlusion_texture = picture.clone();
                }
                material.metallic_roughness_texture = picture;
            }
            Self::Emission => material.emissive_texture = picture,
            Self::Depth => material.depth_map = picture,
        }
    }
}

/// Puts occlusion, roughness and metallic into one picture. One that is not there leaves its number as it is.
fn pack(occlusion: f32, mut read: Vec<Option<RgbaImage>>) -> RgbaImage {
    let sizes = read.iter().flatten().map(RgbaImage::dimensions);
    let (width, height) = sizes.max().expect("made only when one is there");
    let fitted = |picture: RgbaImage| match picture.dimensions() == (width, height) {
        true => picture,
        false => image::imageops::resize(&picture, width, height, FilterType::Triangle),
    };
    let mut parts = read.split_off(1).into_iter().map(|part| part.map(fitted));
    let parts: [_; 3] = std::array::from_fn(|_| parts.next().flatten());
    let white = || RgbaImage::from_pixel(width, height, Rgba([255; 4]));
    let mut packed = read.remove(0).map_or_else(white, fitted);
    for (color, part) in parts.into_iter().enumerate() {
        let Some(part) = part else {
            continue;
        };
        for (texel, part) in packed.pixels_mut().zip(part.pixels()) {
            texel.0[color] = part.0[0];
        }
    }
    for texel in packed.pixels_mut() {
        let dark = 255.0 - f32::from(texel.0[0]);
        texel.0[0] = (255.0 - occlusion * dark).round() as u8;
    }
    packed
}

impl MaterialFile {
    fn check(&self) -> Result<(), String> {
        let share = 0.0..=1.0;
        let is_share = |number: Option<f32>| number.is_none_or(|number| share.contains(&number));
        let rows = [
            (
                is_share(self.metallic)
                    && is_share(self.roughness)
                    && is_share(Some(self.occlusion)),
                "metallic, roughness and occlusion are from 0 to 1",
            ),
            (
                self.bumps >= 0.0,
                "bumps is not below 0; for a normal picture that looks turned inside out, set directx",
            ),
            (
                is_share(Some(self.depth)),
                "depth is from 0 to 1, a part of the picture's width; 0.05 is much",
            ),
            (
                self.tile.min_element() > 0.0,
                "tile is above 0: the width and height of a picture in metres",
            ),
            (
                !matches!(self.alpha, Alpha::CutOut(at) if !(0.0..=1.0).contains(&at)),
                "CutOut is from 0 to 1, such as {\"CutOut\": 0.5}",
            ),
        ];
        if let Some((_, right)) = rows.into_iter().find(|(fits, _)| !fits) {
            return Err(right.into());
        }
        let is_picture = |file: &str| {
            let name = file.to_lowercase();
            inside(Path::new(file)) && PICTURES.iter().any(|ending| name.ends_with(ending))
        };
        match self.files().find(|file| !is_picture(file)) {
            None => Ok(()),
            Some(file) => Err(format!(
                "{file:?} is no picture of it; one is a PNG or JPEG file inside the project's assets directory, such as \"bricks/color.png\""
            )),
        }
    }

    /// The pictures it names.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let sources = (SLOTS.into_iter()).flat_map(|slot| slot.sources(&self.pictures));
        sources.filter(|file| !file.is_empty())
    }

    /// Without its pictures.
    pub fn plain(&self) -> StandardMaterial {
        let Pictures {
            packed,
            roughness,
            metallic,
            emission,
            ..
        } = &self.pictures;
        let or = |own: &str, without: f32| match own.is_empty() && packed.is_empty() {
            true => without,
            false => 1.0,
        };
        let glow = match emission.is_empty() {
            true => LinearRgba::BLACK,
            false => LinearRgba::WHITE,
        };
        StandardMaterial {
            base_color: self.base_color,
            metallic: self.metallic.unwrap_or(or(metallic, 0.0)),
            perceptual_roughness: self.roughness.unwrap_or(or(roughness, 0.5)),
            emissive: self.emissive.unwrap_or(glow),
            flip_normal_map_y: self.directx,
            parallax_depth_scale: self.depth,
            // With fewer the edges of what is deep are ragged.
            max_parallax_layer_count: 32.0,
            parallax_mapping_method: ParallaxMappingMethod::Relief { max_steps: 4 },
            uv_transform: Affine2::from_scale(1.0 / self.tile)
                * Affine2::from_translation(-self.offset),
            alpha_mode: match self.alpha {
                Alpha::Opaque => AlphaMode::Opaque,
                Alpha::CutOut(at) => AlphaMode::Mask(at),
                Alpha::SeeThrough => AlphaMode::Blend,
            },
            double_sided: self.both_sides,
            cull_mode: match self.both_sides {
                true => None,
                false => StandardMaterial::default().cull_mode,
            },
            ..default()
        }
    }

    /// How the pictures lie on a mesh.
    fn lie(&self) -> Lie {
        Lie {
            turn: self.turn,
            bumpy: Slot::Normal.is_in(&self.pictures) || Slot::Depth.is_in(&self.pictures),
            both_sides: self.both_sides,
        }
    }
}

/// What of a material is for the mesh to have.
#[derive(Clone, Copy, PartialEq)]
struct Lie {
    turn: f32,
    bumpy: bool,
    both_sides: bool,
}

impl Lie {
    /// Whether a mesh is right as it is.
    fn fits(self, mesh: &Mesh) -> bool {
        let has = mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT);
        match self.bumpy {
            true => has && self.turn == 0.0,
            // Bevy lights the back of a mesh with tangents as if it were the front, when there is no normal map.
            false => self.turn == 0.0 && !(has && self.both_sides),
        }
    }

    /// The tangents are worked out from the turned pictures, so the light comes from the right side.
    fn lay(self, mesh: &mut Mesh) -> Result<(), String> {
        if self.turn != 0.0 {
            let turn = Vec2::from_angle(self.turn.to_radians());
            let Some(VertexAttributeValues::Float32x2(places)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            else {
                return Err(
                    "it is not laid out for pictures: unwrap it (UV) where it was made".into(),
                );
            };
            for place in places {
                *place = turn.rotate((*place).into()).into();
            }
        }
        mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        match self.bumpy {
            true => mesh.generate_tangents().map_err(|error| {
                format!("its normal and height pictures can't be laid on it: {error}")
            }),
            false => Ok(()),
        }
    }
}

pub fn is_file(file: &str) -> bool {
    inside(Path::new(file)) && file.ends_with(ENDING)
}

/// The path of a material, or of a picture of one, in the project.
pub fn name_of(file: &str) -> String {
    format!("{ASSETS}{file}")
}

pub fn check_component(material: &mut Material) -> Result<(), String> {
    // None yet: someone is about to choose it.
    let named = material.named.values().chain([&material.file]);
    match (named.filter(|file| !file.is_empty())).all(|file| is_file(file)) {
        true => Ok(()),
        false => Err(no_file()),
    }
}

fn no_file() -> String {
    format!(
        "a material is a file's path inside the project's assets directory that ends in {ENDING}, such as \"materials/brick{ENDING}\""
    )
}

/// Refuses files that are not there or wrong, and names that the model of the same entity does not have.
pub fn check(
    registry: &TypeRegistry,
    templates: &Templates,
    project: &Path,
    components: &Components,
) -> Result<(), String> {
    let of = |name: &str| components.get(name).unwrap_or(&Value::Null);
    let named = of("Material")["named"].as_object().into_iter().flatten();
    let surfaces = of("Terrain")["surfaces"].as_array().into_iter().flatten();
    let files = [&of("Material")["file"]].into_iter();
    let files = files.chain(named.clone().map(|(_, file)| file));
    let files = files.chain(surfaces.map(|surface| &surface["material"]));
    for file in files
        .filter_map(|file| file.as_str())
        .filter(|file| !file.is_empty())
    {
        read(registry, project, file).map_err(|error| told(file, &error))?;
    }
    let model = components.get("Model").and_then(|path| path.as_str());
    let known = model.and_then(|path| templates.materials(&model::name_of(path)));
    match known {
        None => Ok(()),
        Some(known) => (named.map(|(name, _)| name))
            .try_for_each(|name| graph::known("material", name, known.iter().map(String::as_str))),
    }
}

/// An error of a whole file.
fn whole(text: String) -> ScriptError {
    ScriptError {
        line: None,
        column: None,
        text,
    }
}

fn text_of(project: &Path, file: &str) -> Result<String, ScriptError> {
    fs::read_to_string(project.join(ASSETS).join(file)).map_err(|error| {
        let all = all(project);
        whole(match &close(file, all.iter().map(String::as_str))[..] {
            [] => format!("{error}; the project's materials are {all:?}"),
            close => format!("{error}; close to it are {close:?}"),
        })
    })
}

pub fn read(
    registry: &TypeRegistry,
    project: &Path,
    file: &str,
) -> Result<MaterialFile, ScriptError> {
    parse(registry, project, &text_of(project, file)?)
}

fn parse(registry: &TypeRegistry, project: &Path, text: &str) -> Result<MaterialFile, ScriptError> {
    let there = |file: &str| project.join(ASSETS).join(file);
    let material: MaterialFile =
        author::from_text(registry, text).map_err(|error| misread(&error))?;
    material.check().map_err(whole)?;
    if let Some(gone) = material.files().find(|file| !there(file).is_file()) {
        return Err(whole(format!("there is no file {:?}", name_of(gone))));
    }
    Ok(material)
}

/// Those that the project has.
fn all(project: &Path) -> Vec<String> {
    let assets = project.join(ASSETS);
    let found = locus_cook::files(&assets, &["json"]).unwrap_or_default();
    let named = found.iter().filter_map(|path| {
        let file = path.strip_prefix(&assets).ok()?.to_str()?;
        is_file(file).then(|| file.to_owned())
    });
    named.collect()
}

/// A material file that is in use.
struct Known {
    /// Those of itself and of its pictures, by their paths in `assets/`.
    stamps: Vec<(String, Stamp)>,
    /// As it is shown: the last version that made sense.
    file: MaterialFile,
    /// It stays the same for as long as the file is in use.
    material: Handle<StandardMaterial>,
    pictures: Vec<blake3::Hash>,
    /// The version that is to be shown next.
    coming: Option<(MaterialFile, Work)>,
}

#[derive(Resource, Default)]
pub struct Materials {
    known: BTreeMap<String, Known>,
    pictures: HashMap<blake3::Hash, Handle<Image>>,
    /// Meshes of models that are laid out in another way for a material, by the mesh, each with how.
    laid: HashMap<AssetId<Mesh>, Vec<(Lie, Handle<Mesh>)>>,
}

/// What a part of a model has by its own file, while it has something else.
#[derive(Component)]
pub struct Own {
    mesh: Mesh3d,
    levels: Option<Levels>,
    material: MeshMaterial3d<StandardMaterial>,
}

pub fn plugin(app: &mut App) {
    app.register_type::<MaterialFile>()
        .init_resource::<Materials>()
        .add_observer(|material: On<Insert<Material>>, mut commands: Commands| {
            commands.entity(material.entity).queue_silenced(lay_one);
        })
        .add_observer(|material: On<Remove<Material>>, mut commands: Commands| {
            commands.entity(material.entity).queue_silenced(lay_one);
        })
        .add_systems(PreUpdate, refresh.before(execute::work))
        .add_systems(PostUpdate, follow_meshes.after(AssetEventSystems));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        // Bevy 0.20 leaves open which comes first. A material and its pictures are loaded anew in the same frame, and it
        // would go on with the old ones if it did. Only a system can be put between two of others.
        render.add_systems(
            Render,
            (|| {})
                .after(prepare_assets::<GpuImage>)
                .before(prepare_erased_assets::<MeshMaterial3d<StandardMaterial>>)
                .before(prepare_erased_assets::<MeshMaterial3d<GroundMaterial>>),
        );
    }
}

fn lay_one(entity: EntityWorldMut) {
    let id = entity.id();
    lay(entity.into_world_mut(), id);
}

/// The files that a component names.
fn files(material: &Material) -> impl Iterator<Item = &String> {
    let files = material.named.values().chain([&material.file]);
    files.filter(|file| !file.is_empty())
}

/// Reads the files anew that changed, and forgets those that nothing uses.
fn refresh(world: &mut World) {
    let mut users = world.query::<&Material>();
    let used: BTreeSet<String> = users.iter(world).flat_map(files).cloned().collect();
    let assets = world.resource::<Project>().0.join(ASSETS);
    let Materials {
        known, pictures, ..
    } = &mut *world.resource_mut::<Materials>();
    if known.is_empty() {
        return;
    }
    known.retain(|file, _| used.contains(file));
    pictures.retain(|hash, _| known.values().any(|known| known.pictures.contains(hash)));
    let is_old = |(file, was): &(String, Stamp)| stamp(&assets, file) != *was;
    let changed: Vec<String> = (known.iter())
        .filter(|(_, known)| known.stamps.iter().any(is_old))
        .map(|(file, _)| file.clone())
        .collect();
    for file in changed {
        begin(world, &file);
    }
    settle(world);
}

/// Has a file read, and its pictures worked up beside the game. `settle` shows it.
fn begin(world: &mut World, file: &str) {
    let project = world.resource::<Project>().0.clone();
    let assets = project.join(ASSETS);
    // Before what they hold, so that a change in between is seen as one.
    let own = (file.to_owned(), stamp(&assets, file));
    let registry = world.resource::<AppTypeRegistry>().read();
    let read = read(&registry, &project, file);
    drop(registry);
    let support = world.get_resource::<CompressedImageFormatSupport>();
    let support = support.map_or(CompressedImageFormats::NONE, |support| support.0);
    let is_known = world.resource::<Materials>().known.contains_key(file);
    if !is_known {
        let look = read.as_ref().ok().cloned().unwrap_or_default();
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let known = Known {
            stamps: Vec::new(),
            material: materials.add(look.plain()),
            pictures: Vec::new(),
            coming: None,
            // Until its pictures are there, it has their place in numbers.
            file: MaterialFile {
                pictures: Pictures::default(),
                ..look
            },
        };
        let known_ones = &mut world.resource_mut::<Materials>().known;
        known_ones.insert(file.into(), known);
    }
    let known = &mut world.resource_mut::<Materials>().known;
    let known = known.get_mut(file).expect("put there above");
    let error = match read {
        Ok(look) => {
            let named = look.files().map(|file| (file.into(), stamp(&assets, file)));
            known.stamps = [own].into_iter().chain(named).collect();
            let (of, file) = (look.clone(), file.to_owned());
            let work = async move {
                let made = cook(&project, &file, &of, cooked::format(support))?;
                let load = |made| load(made, support);
                made.into_par_iter().map(load).collect()
            };
            known.coming = Some((look, AsyncComputeTaskPool::get().spawn(work)));
            return;
        }
        Err(error) => error,
    };
    // Its pictures may come back too.
    known.stamps.retain(|(name, _)| name != file);
    (known.stamps.iter_mut()).for_each(|(name, was)| *was = stamp(&assets, name));
    known.stamps.push(own);
    let then = match is_known {
        true => "It stays as it was",
        false => "Until it is right it is plain",
    };
    let file = name_of(file);
    let error = format!("{}. {then}", told(&file, &error));
    server::say(world, Level::Error, &file, error);
}

/// What a cooked file holds, and whether it was made just now as it was not there.
pub fn kept(
    place: Option<&Path>,
    make: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, bool), String> {
    if let Some(bytes) = place.and_then(|place| fs::read(place).ok()) {
        return Ok((bytes, false));
    }
    let bytes = make()?;
    if let Some(place) = place {
        locus_cook::keep(place, &bytes)?;
    }
    Ok((bytes, true))
}

/// A picture of a material as the GPU takes it, in a KTX2 file.
struct Cooked {
    slot: Slot,
    /// Of all that it is made from.
    hash: blake3::Hash,
    bytes: Vec<u8>,
    /// Where the project keeps it, if it is compressed.
    place: Option<PathBuf>,
    is_new: bool,
}

/// The pictures of a material from the project's `.locus` or, where they are not there, made anew.
fn cook(
    project: &Path,
    file: &str,
    of: &MaterialFile,
    format: Option<Format>,
) -> Result<Vec<Cooked>, String> {
    let shelf = format.map(|format| locus_cook::kitchen(project, format).join(name_of(file)));
    let slots: Vec<Slot> = (SLOTS.into_iter())
        .filter(|slot| slot.is_in(&of.pictures))
        .collect();
    let make = |slot: &Slot| {
        let sources = slot.sources(&of.pictures);
        let read = |file: &&str| match *file {
            "" => Ok(None),
            file => (fs::read(project.join(ASSETS).join(file)).map(Some))
                .map_err(|error| format!("{file}: {error}")),
        };
        let read: Vec<Option<Vec<u8>>> = sources.iter().map(read).collect::<Result<_, _>>()?;
        let (role, number) = (slot.role(of), slot.number(of));
        let cooker = locus_cook::VERSION;
        let how = format!("{VERSION} {cooker} {format:?} {slot:?} {role:?} {number}");
        let mut hash = blake3::Hasher::new();
        hash.update(how.as_bytes());
        for bytes in &read {
            hash.update(locus_cook::content(bytes.as_deref().unwrap_or_default()).as_bytes());
        }
        let hash = hash.finalize();
        let name = &hash.to_hex()[..32];
        let place = (shelf.as_ref()).map(|shelf| shelf.join(name).with_extension("ktx2"));
        let (bytes, is_new) = kept(place.as_deref(), || {
            let open = |(bytes, file): (Option<Vec<u8>>, &&str)| {
                let picture = bytes.map(|bytes| image::load_from_memory(&bytes));
                let picture = picture.transpose();
                let picture = picture.map_err(|error| format!("{file}: {error}"))?;
                Ok(picture.map(|picture| picture.into_rgba8()))
            };
            let read = read.into_iter().zip(&sources).map(open);
            let picture = slot.draw(number, read.collect::<Result<_, String>>()?);
            locus_cook::cook_picture(picture, role, format)
                .map_err(|error| format!("{sources:?}: {error}"))
        })?;
        Ok(Cooked {
            slot: *slot,
            hash,
            bytes,
            place,
            is_new,
        })
    };
    let made = (slots.par_iter().map(make)).collect::<Result<Vec<_>, String>>()?;
    if let Some(shelf) = &shelf {
        forget_others(shelf, |file| {
            made.iter().any(|made| made.place.as_deref() == Some(file))
        });
    }
    Ok(made)
}

/// Takes away what was made of earlier versions.
pub fn forget_others(shelf: &Path, is_of_now: impl Fn(&Path) -> bool) {
    for old in locus_cook::files(shelf, &["ktx2"]).unwrap_or_default() {
        if !is_of_now(&old) {
            // Another engine may have, or be reading it.
            let _ = fs::remove_file(old);
        }
    }
}

fn load(made: Cooked, support: CompressedImageFormats) -> Result<Made, String> {
    let Cooked {
        slot,
        hash,
        bytes,
        place,
        ..
    } = made;
    let is_color = matches!(slot, Slot::Color | Slot::Emission);
    let image = open_cooked(&bytes, place.as_deref(), support, is_color)?;
    Ok((slot, hash, image))
}

/// A picture from a KTX2 file, which is made anew the next time if this one is spoilt.
pub fn open_cooked(
    bytes: &[u8],
    place: Option<&Path>,
    support: CompressedImageFormats,
    is_color: bool,
) -> Result<Image, String> {
    let image = Image::from_buffer(
        bytes,
        ImageType::Format(ImageFormat::Ktx2),
        support,
        is_color,
        ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            // Floors and walls are mostly seen at a low angle.
            anisotropy_clamp: 16,
            mipmap_filter: ImageFilterMode::Linear,
            ..ImageSamplerDescriptor::linear()
        }),
        RenderAssetUsages::RENDER_WORLD,
    );
    image.map_err(|error| {
        if let Some(place) = place {
            let _ = fs::remove_file(place);
        }
        format!("its cooked pictures are spoilt: {error}")
    })
}

/// The pictures that the materials of a project are made of, by their paths in `assets/`.
#[cfg(feature = "tools")]
pub fn sources(project: &Path) -> BTreeSet<String> {
    let mut registry = TypeRegistry::new();
    registry.register::<MaterialFile>();
    let read = |file: String| read(&registry, project, &file).ok();
    let all = all(project).into_iter().filter_map(read);
    all.flat_map(|of| of.files().map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

/// Cooks the pictures of all material files of a project, and tells of each.
#[cfg(feature = "tools")]
pub fn cook_all(project: &Path, format: Format, mut tell: impl FnMut(Report)) {
    let mut registry = TypeRegistry::new();
    registry.register::<MaterialFile>();
    for file in all(project) {
        let made = read(&registry, project, &file)
            .map_err(|error| told(&file, &error))
            .and_then(|of| cook(project, &file, &of, Some(format)));
        // By what the project calls it, as with models.
        let cooked = locus_cook::kitchen(Path::new(""), format).join(name_of(&file));
        let did = match made {
            Err(error) => Did::Failed { error },
            Ok(made) if made.iter().all(|made| !made.is_new) => Did::Fresh { cooked },
            Ok(made) => Did::Cooked {
                cooked,
                textures: made.len(),
                meshes: 0,
                bytes: made.iter().map(|made| made.bytes.len()).sum(),
            },
        };
        let file = name_of(&file);
        tell(Report { file, did });
    }
}

/// Shows the materials that are ready. Whether none is left; what depends on how the scene looks waits for that.
pub fn settle(world: &mut World) -> bool {
    let mut done = Vec::new();
    let mut is_all = true;
    for (file, known) in &mut world.resource_mut::<Materials>().known {
        let Some((_, task)) = &mut known.coming else {
            continue;
        };
        match block_on(poll_once(task)) {
            Some(made) => {
                let (look, _) = known.coming.take().expect("just polled");
                done.push((file.clone(), look, made));
            }
            None => is_all = false,
        }
    }
    let mut shown = BTreeSet::new();
    for (file, look, made) in done {
        let made = match made {
            Ok(made) => made,
            Err(error) => {
                server::say(
                    world,
                    Level::Error,
                    &name_of(&file),
                    format!("{error}. It stays as it was"),
                );
                continue;
            }
        };
        let mut material = look.plain();
        let mut hashes = Vec::new();
        world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
            let known = &mut world.resource_mut::<Materials>().pictures;
            for (slot, hash, image) in made {
                // Materials that differ in their numbers often share their pictures.
                let picture = known.entry(hash).or_insert_with(|| images.add(image));
                slot.put(&mut material, picture.clone(), &look);
                hashes.push(hash);
            }
        });
        let known = &mut world.resource_mut::<Materials>().known;
        let known = known.get_mut(&file).expect("it was waited for");
        known.file = look;
        known.pictures = hashes;
        let id = known.material.id();
        (world
            .resource_mut::<Assets<StandardMaterial>>()
            .insert(id, material))
        .expect("its handle is kept");
        shown.insert(file);
    }
    if shown.is_empty() {
        return is_all;
    }
    // Their meshes may have to be laid out in another way.
    let mut users = world.query::<(Entity, &Material)>();
    let users: Vec<Entity> = (users.iter(world))
        .filter(|(_, material)| files(material).any(|file| shown.contains(file)))
        .map(|(entity, _)| entity)
        .collect();
    for entity in users {
        lay(world, entity);
    }
    world.resource_mut::<Looks>().given += 1;
    is_all
}

/// The material of a file, and how the file has it now.
fn need(world: &mut World, file: &str) -> (Handle<StandardMaterial>, MaterialFile) {
    if !world.resource::<Materials>().known.contains_key(file) {
        begin(world, file);
    }
    let known = &world.resource::<Materials>().known[file];
    (known.material.clone(), known.file.clone())
}

/// What a Shape is to be made of, if its entity has a `Material`.
pub fn of_shape(
    world: &mut World,
    entity: Entity,
) -> Option<(Handle<StandardMaterial>, MaterialFile)> {
    let file = &world.get::<Material>(entity)?.file;
    let file = Some(file.clone()).filter(|file| !file.is_empty())?;
    Some(need(world, &file))
}

/// Gives the mesh of a Shape, laid out in metres, what the material asks for.
pub fn lay_on(of: &MaterialFile, mesh: &mut Mesh) {
    let lie = of.lie();
    if !lie.fits(mesh) {
        lie.lay(mesh).expect("a shape has all that it takes");
    }
}

/// Gives a Shape, or all parts of a model from an entity down, the material that they should have now.
pub fn lay(world: &mut World, entity: Entity) {
    if world.get::<shape::Shape>(entity).is_some() {
        shape::show(world.entity_mut(entity));
    }
    let mut parts = Vec::new();
    let mut below = vec![entity];
    while let Some(entity) = below.pop() {
        for child in world.get::<Children>(entity).into_iter().flatten() {
            below.push(*child);
            // A copy of a Scatter has no node above it.
            let is_part = world.get::<Part>(*child).is_some() && world.get::<Far>(*child).is_none();
            if is_part && world.get::<Inner>(entity).is_some() {
                parts.push((*child, entity));
            }
        }
    }
    let mut changed = false;
    for (part, node) in &parts {
        let name = world.get::<GltfMaterialName>(*part);
        let file = file_of(world, *node, name.map(|name| name.0.as_str()));
        changed |= dress(world, *part, file);
    }
    if let Some(material) = world.get::<Material>(entity)
        && !parts.is_empty()
    {
        let names: BTreeSet<&str> = (parts.iter())
            .filter_map(|(part, _)| world.get::<GltfMaterialName>(*part))
            .map(|name| name.0.as_str())
            .collect();
        for name in material
            .named
            .keys()
            .filter(|name| !names.contains(name.as_str()))
        {
            error!("no part has the material {name:?} that a Material names; there are {names:?}");
        }
    }
    if changed && let Some(of) = scatter::above(world, entity) {
        scatter::renew(world, of);
    }
}

/// The file for a part of a model by the nearest `Material` that says one, from its node up to the model.
fn file_of(world: &World, node: Entity, name: Option<&str>) -> Option<String> {
    let mut at = node;
    loop {
        if let Some(material) = world.get::<Material>(at) {
            let named = name.and_then(|name| material.named.get(name));
            let mut files = named.into_iter().chain([&material.file]);
            if let Some(file) = files.find(|file| !file.is_empty()) {
                return Some(file.clone());
            }
        }
        if world.get::<Model>(at).is_some() {
            return None;
        }
        at = world.get::<ChildOf>(at)?.parent();
    }
}

/// Whether anything was changed on the part.
fn dress(world: &mut World, part: Entity, file: Option<String>) -> bool {
    let mesh = first_mesh(world, part).cloned().map(Mesh3d);
    let look = mesh.zip(world.get(part).cloned());
    let Some((now, now_of)): Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)> = look else {
        return false;
    };
    let own = world.entity_mut(part).take::<Own>();
    if file.is_none() && own.is_none() {
        return false;
    }
    let own = own.unwrap_or_else(|| Own {
        mesh: now.clone(),
        levels: world.get(part).cloned(),
        material: now_of.clone(),
    });
    let Some(file) = file else {
        let mut part = world.entity_mut(part);
        part.insert((own.mesh, own.material));
        if let Some(levels) = own.levels {
            part.insert(levels);
        }
        return true;
    };
    let (material, look) = need(world, &file);
    let lie = look.lie();
    let mesh = Mesh3d(laid(world, &own.mesh, lie));
    let is_new = mesh != now || material != now_of.0;
    if is_new {
        let levels = (own.levels.as_ref()).map(|levels| levels.with(|mesh| laid(world, mesh, lie)));
        let mut part = world.entity_mut(part);
        part.insert((mesh, MeshMaterial3d(material)));
        if let Some(levels) = levels {
            part.insert(levels);
        }
    }
    world.entity_mut(part).insert(own);
    is_new
}

/// A mesh of a model as a material needs it: itself or, for all parts that show it, one other.
fn laid(world: &mut World, own: &Handle<Mesh>, lie: Lie) -> Handle<Mesh> {
    world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
        let Some(mesh) = meshes.get(own).filter(|mesh| !lie.fits(mesh)) else {
            return own.clone();
        };
        let others = &mut world.resource_mut::<Materials>().laid;
        let others = others.entry(own.id()).or_default();
        if let Some((_, other)) = others.iter().find(|(known, _)| *known == lie) {
            return other.clone();
        }
        let mut other = mesh.clone();
        match lie.lay(&mut other) {
            Ok(()) => {
                let other = meshes.add(other);
                others.push((lie, other.clone()));
                other
            }
            Err(error) => {
                let path = own.path().map(ToString::to_string).unwrap_or_default();
                error!("{path} has its material in part: {error}");
                own.clone()
            }
        }
    })
}

/// A model that is loaded again, or cooked, has new meshes in the place of the old.
fn follow_meshes(
    mut events: MessageReader<AssetEvent<Mesh>>,
    mut materials: ResMut<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Modified { id } => {
                for (lie, other) in materials.laid.get(id).into_iter().flatten() {
                    let new = meshes
                        .get(*id)
                        .cloned()
                        .map(|mut mesh| (lie.lay(&mut mesh), mesh));
                    if let Some((Ok(()), mesh)) = new {
                        meshes.insert(other.id(), mesh).expect("its handle is kept");
                    }
                }
            }
            AssetEvent::Removed { id } => drop(materials.laid.remove(id)),
            _ => {}
        }
    }
}

/// The answer to the `Materials` command.
pub fn list(
    world: &mut World,
    id: Option<Id>,
    asked: Option<&str>,
) -> Result<Listed, CommandError> {
    let named = id.map(|id| {
        let entity = (world.resource::<Ids>().get(id)).ok_or(CommandError::NoEntity(id))?;
        let file = (entity.whole()).and_then(|entity| instance::file_at(world, entity));
        let templates = world.resource::<Templates>();
        let names = file.and_then(|file| templates.materials(&file));
        names
            .map(<[String]>::to_vec)
            .ok_or_else(|| CommandError::NoComponent("Model".into()))
    });
    let mut users: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    let project = world.resource::<Project>().0.clone();
    for file in all(&project) {
        users.insert(file, Vec::new());
    }
    match asked {
        Some(file) if !is_file(file) => return Err(CommandError::BadValue(no_file())),
        // Also one that is not there, to say so.
        Some(file) => drop(users.entry(file.into()).or_default()),
        None => {}
    }
    let mut found = world.query::<(&SceneId, &Material)>();
    for (id, material) in found.iter(world) {
        for file in files(material).collect::<BTreeSet<_>>() {
            users.entry(file.clone()).or_default().push(id.0);
        }
    }
    let mut terrains = world.query::<(&SceneId, &Terrain)>();
    for (id, terrain) in terrains.iter(world) {
        let named = terrain.surfaces.iter().map(|surface| &surface.material);
        for file in named
            .filter(|file| !file.is_empty())
            .collect::<BTreeSet<_>>()
        {
            users.entry(file.clone()).or_default().push(id.0);
        }
    }
    let registry = world.resource::<AppTypeRegistry>().read();
    // Also when a picture is not there: the others can be seen and changed.
    let value = asked.and_then(|file| {
        let text = text_of(&project, file).ok()?;
        let read = author::from_text::<MaterialFile>(&registry, &text).ok()?;
        Some(author::to_json(&registry, &read))
    });
    let files = users.into_iter().map(|(file, mut entities)| {
        entities.sort_unstable();
        locus_protocol::Material {
            error: read(&registry, &project, &file).err(),
            file,
            entities,
        }
    });
    Ok(Listed {
        files: files.collect(),
        named: named.transpose()?.unwrap_or_default(),
        value,
        schema: form(&registry),
        default: author::to_json(&registry, &MaterialFile::default()),
    })
}

/// What is in material files, by their paths in `assets/`; `None` for one that is not there.
pub type Texts = BTreeMap<String, Option<String>>;

/// The `SetMaterial` command.
pub fn set(
    world: &mut World,
    file: String,
    path: &str,
    value: Value,
    gesture: Option<Gesture>,
) -> Result<Reply, CommandError> {
    if !is_file(&file) {
        return Err(CommandError::BadValue(no_file()));
    }
    let project = world.resource::<Project>().0.clone();
    let place = project.join(ASSETS).join(&file);
    let before = match fs::read_to_string(&place) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(file_error(&place, error)),
    };
    let wrong = |error| CommandError::BadValue(told(&file, &error));
    let content = match (path, &before) {
        ("", _) => value,
        (_, None) => put_in(json!({}), path, value).map_err(|error| wrong(whole(error)))?,
        (_, Some(text)) => {
            let now = serde_json::from_str(text).map_err(|error| wrong(misread(&error)))?;
            put_in(now, path, value).map_err(|error| wrong(whole(error)))?
        }
    };
    let text = serde_json::to_string_pretty(&content).expect("it is JSON") + "\n";
    let registry = world.resource::<AppTypeRegistry>().read();
    // Not where in the text it is: nobody has seen that.
    parse(&registry, &project, &text)
        .map_err(|error| CommandError::BadValue(format!("{file}: {}", error.text)))?;
    drop(registry);
    if before.as_ref() != Some(&text) {
        write(&place, Some(&text)).map_err(|error| file_error(&place, error))?;
    }
    let state = |text| State {
        materials: [(file.clone(), text)].into(),
        ..default()
    };
    edit::note(world, state(before), state(Some(text)), gesture);
    Ok(Reply::Done)
}

/// The content of a file with something else at a path. Null takes out what is there.
fn put_in(mut content: Value, path: &str, value: Value) -> Result<Value, String> {
    let (within, name) = path.rsplit_once('.').unwrap_or(("", path));
    let mut at = &mut content;
    for step in within.split('.').filter(|step| !step.is_empty()) {
        let fields = at.as_object_mut();
        let fields = fields.ok_or_else(|| format!("no field at {path:?}"))?;
        at = fields.entry(step).or_insert_with(|| json!({}));
    }
    let fields = (at.as_object_mut()).ok_or_else(|| format!("no field at {path:?}"))?;
    match value {
        Value::Null => drop(fields.shift_remove(name)),
        value => drop(fields.insert(name.into(), value)),
    }
    Ok(content)
}

fn write(place: &Path, text: Option<&str>) -> std::io::Result<()> {
    let Some(text) = text else {
        return fs::remove_file(place);
    };
    fs::create_dir_all(place.parent().expect("it is below the project"))?;
    write_whole(place, text)
}

/// Puts files back, as undo and redo do. `now` is what they hold if nobody else has changed them.
pub fn put(world: &World, now: &Texts, then: &Texts) {
    let assets = world.resource::<Project>().0.join(ASSETS);
    for (file, text) in then {
        let place = assets.join(file);
        if fs::read_to_string(&place).ok() != now[file] {
            warn!("{file} was changed by another program since: that stays");
        } else if let Err(error) = write(&place, text.as_deref()) {
            error!("{}: {error}", place.display());
        }
    }
}

/// The schema of a material file.
pub fn form(registry: &TypeRegistry) -> Value {
    schema(registry, TypeId::of::<MaterialFile>())
}
