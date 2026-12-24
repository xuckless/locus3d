//! What is seen from afar: many things as one mesh of few triangles, some of them as pictures. It is made beside the game
//! from the files themselves, and nobody but the eye knows of it. The cells that are away (`cells::far`) and the copies of a
//! `Scatter` (`terrain::patches`) are shown with it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Affine3A;
use bevy::mesh::{AttributeQuantization, Indices, MeshAttributeCompressionFlags};
use bevy::mesh::{MeshCompressionArgs, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use locus_cook::still::{self, Simple, Still, Views, frame, side};

use crate::instance::{Stamp, stamp};
use crate::material::{self, MaterialFile};
use crate::model::{self, ASSETS, Part};
#[cfg(feature = "tools")]
use crate::player::is_packed;
use crate::script::Project;
use crate::terrain::{Drafts, Files};

/// How far off something may be, for each metre that it is away: 0.7 pixels of a picture 1080 high.
pub const BLUR: f32 = 0.000_55;
/// So far the eye goes, in metres, before anybody looks again what has to be finer.
pub const NEAR: f32 = 4.0;
/// Errors across that something has at most to be shown as its pictures, which have no more pixels than that.
const LARGE: f32 = 180.0;

/// On a mesh that stands for others: they are what is asked about, looked at and hit.
#[derive(Component)]
pub struct Painted;

/// A mesh in the making. With uvs it shows a picture, and without them its colours.
#[derive(Default)]
pub struct Mold {
    pub places: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub colors: Vec<Vec3>,
    uvs: Vec<Vec2>,
    tangents: Vec<Vec4>,
    pub indices: Vec<u32>,
}

/// What a file says, for as long as it is the same.
struct Memo<T>(Mutex<BTreeMap<String, Kept<T>>>);

/// It is read by the first who asks, for whom the others wait.
type Kept<T> = (Stamp, Arc<OnceLock<T>>);

impl<T> Default for Memo<T> {
    fn default() -> Self {
        Self(default())
    }
}

impl<T: Clone> Memo<T> {
    fn get(&self, name: &str, stamp: Stamp, read: impl FnOnce() -> T) -> T {
        let known = {
            let mut all = self.0.lock().expect("nobody fails while he has it");
            let known = all.entry(name.into()).or_default();
            if known.0 != stamp {
                *known = (stamp, default());
            }
            known.1.clone()
        };
        known.get_or_init(read).clone()
    }
}

/// What many need.
#[derive(Default)]
struct Shared {
    models: Memo<Option<Arc<Still>>>,
    /// The mean colours of pictures.
    pictures: Memo<Vec3>,
}

/// A file as it was when it was read: itself, and how often it had been sculpted since.
pub type Print = (Stamp, Option<u64>);

/// A model that is shown as its pictures, by its name.
pub type Drawn = (String, Arc<Still>);

/// The meshes of what is seen together: one of colours, and one for each model that is shown as its pictures.
pub type Meshes = Vec<(Option<Drawn>, Mesh)>;

/// The materials that they are shown with, and what is known of files.
#[derive(Resource, Default)]
pub struct Gallery {
    shared: Arc<Shared>,
    plain: Option<Handle<StandardMaterial>>,
    drawn: BTreeMap<String, (Arc<Still>, Handle<StandardMaterial>)>,
    /// From where a picture is being taken, if not by a camera of the scene. In the coordinates of the world.
    pub also: Option<Vec3>,
}

/// Reads files for this, on any thread.
pub struct Studio {
    pub project: PathBuf,
    pub registry: AppTypeRegistry,
    pub drafts: Drafts,
    shared: Arc<Shared>,
    /// All that was read, by their names in the project.
    pub files: BTreeMap<String, Print>,
}

/// What is seen together, in the making.
#[derive(Default)]
pub struct Sketch {
    pub colored: Mold,
    pictures: BTreeMap<String, (Arc<Still>, Mold)>,
}

/// How often the distance has doubled since the `reach`. One that is shown changes only when it is well past the border.
pub fn ring(far: f32, reach: f32, now: Option<u32>) -> u32 {
    const SLACK: f32 = 0.1;
    let exact = (far / reach).max(1.0).log2();
    match now {
        Some(now) if (now as f32 - SLACK..now as f32 + 1.0 + SLACK).contains(&exact) => now,
        _ => exact as u32,
    }
}

/// Shows meshes as what is below an entity.
pub fn hang(world: &mut World, meshes: Meshes, on: Entity) {
    world.resource_scope(|world, mut gallery: Mut<Gallery>| {
        for (picture, mesh) in meshes {
            let material = match picture {
                None => (gallery.plain.get_or_insert_with(|| plain(world))).clone(),
                Some((name, still)) => drawn(world, &mut gallery.drawn, name, still),
            };
            let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
            let look = (Mesh3d(mesh), MeshMaterial3d(material));
            world.spawn((look, Part, Painted, Transform::default(), ChildOf(on)));
        }
    });
}

fn plain(world: &mut World) -> Handle<StandardMaterial> {
    (world.resource_mut::<Assets<StandardMaterial>>()).add(StandardMaterial {
        perceptual_roughness: 0.9,
        // The skirts of the ground, and whatever is open.
        cull_mode: None,
        ..default()
    })
}

/// The material that shows a model as its pictures.
fn drawn(
    world: &mut World,
    drawn: &mut BTreeMap<String, (Arc<Still>, Handle<StandardMaterial>)>,
    name: String,
    still: Arc<Still>,
) -> Handle<StandardMaterial> {
    if let Some((of, material)) = drawn.get(&name)
        && Arc::ptr_eq(of, &still)
    {
        return material.clone();
    }
    let views = still.views.as_ref().expect("asked for by its uvs");
    let image = |versions: &[Vec<u8>], format| {
        let side = Views::WIDTH as u32;
        let mut image = Image::new_uninit(
            Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            format,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.data = Some(versions.concat());
        image.texture_descriptor.mip_level_count = versions.len() as u32;
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        image
    };
    let color = image(&views.colors, TextureFormat::Rgba8UnormSrgb);
    let normal = image(&views.normals, TextureFormat::Rgba8Unorm);
    let mut images = world.resource_mut::<Assets<Image>>();
    let (color, normal) = (images.add(color), images.add(normal));
    let material = StandardMaterial {
        base_color_texture: Some(color),
        normal_map_texture: Some(normal),
        perceptual_roughness: 0.9,
        alpha_mode: AlphaMode::Mask(0.5),
        ..default()
    };
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(material);
    drawn.insert(name, (still, material.clone()));
    material
}

impl Mold {
    pub fn add(&mut self, simple: &Simple, at: Affine3A, color: Option<Vec3>) {
        let first = self.places.len() as u32;
        let turn = at.matrix3.inverse().transpose();
        let places = simple.places.iter();
        (self.places).extend(places.map(|place| at.transform_point3((*place).into())));
        let normals = simple.normals.iter();
        (self.normals).extend(normals.map(|normal| {
            let normal = turn * Vec3A::from(*normal);
            Vec3::from(normal.normalize_or(Vec3A::Y))
        }));
        let colors = simple.colors.iter();
        (self.colors).extend(colors.map(|own| color.unwrap_or(Vec3::from(*own))));
        (self.indices).extend(simple.indices.iter().map(|corner| corner + first));
    }

    /// Two squares that cross, each with the pictures of its two sides.
    fn cross(&mut self, still: &Still, at: Affine3A) {
        let turn = at.matrix3.inverse().transpose();
        for index in 0..4 {
            let (middle, half) = frame(index, still.low.into(), still.high.into());
            let [towards, right] = side(index);
            let first = self.places.len() as u32;
            let normal = Vec3::from((turn * Vec3A::from(towards)).normalize_or(Vec3A::Z));
            let tangent = (at.matrix3 * Vec3A::from(right)).normalize_or(Vec3A::X);
            let corner = vec2((index % 2) as f32, (index / 2) as f32) / 2.0;
            for [x, y] in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
                let place = middle + right * half.x * x + Vec3::Y * half.y * y;
                self.places.push(at.transform_point3(place));
                self.normals.push(normal);
                self.tangents.push(tangent.extend(1.0));
                self.uvs.push(corner + vec2(x + 1.0, 1.0 - y) / 4.0);
            }
            (self.indices).extend([0, 1, 2, 0, 2, 3].map(|corner| corner + first));
        }
    }

    fn finish(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.places)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_indices(Indices::U32(self.indices));
        if self.uvs.is_empty() {
            let colors: Vec<Vec4> = (self.colors.iter())
                .map(|color| color.extend(1.0))
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        } else {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents);
        }
        // The places stay exact, or the borders of cells would not meet.
        let args = MeshCompressionArgs {
            compress_indices: true,
            quantize_attributes: (&[(Mesh::ATTRIBUTE_COLOR.id, AttributeQuantization::Unorm16)])
                .into(),
            compress_attributes: MeshAttributeCompressionFlags::COMPRESS_NORMAL
                | MeshAttributeCompressionFlags::COMPRESS_TANGENT,
        };
        if let Err(error) = mesh.compress_mesh(&args) {
            warn!("a cell far away takes more memory than it should: {error:?}");
        }
        mesh
    }
}

impl Studio {
    pub fn new(world: &World) -> Self {
        Self {
            project: world.resource::<Project>().0.clone(),
            registry: world.resource::<AppTypeRegistry>().clone(),
            drafts: world.resource::<Files>().drafts(),
            shared: world.resource::<Gallery>().shared.clone(),
            files: default(),
        }
    }

    /// Notes that something is made from a file, and says which version it is.
    pub fn note(&mut self, name: &str) -> Stamp {
        let stamp = stamp(&self.project, name);
        let sculpted = name.strip_prefix(ASSETS);
        let sculpted = sculpted.and_then(|file| Some(self.drafts.get(file)?.0));
        self.files.insert(name.into(), (stamp, sculpted));
        stamp
    }

    /// The mean colour of what a material is.
    pub fn mean(&mut self, look: &MaterialFile) -> Vec3 {
        let own = look.base_color.to_linear().to_vec3();
        let file = &look.pictures.color;
        if file.is_empty() {
            return own;
        }
        let name = material::name_of(file);
        let stamp = self.note(&name);
        let path = self.project.join(&name);
        own * (self.shared.pictures).get(&name, stamp, || {
            let Ok(picture) = image::open(path) else {
                return Vec3::ONE;
            };
            let [r, g, b] = locus_cook::mean(&picture);
            Color::srgb_u8(r, g, b).to_linear().to_vec3()
        })
    }

    /// The mean colour of a material file.
    pub fn painted(&mut self, file: &str) -> Option<Vec3> {
        if file.is_empty() {
            return None;
        }
        self.note(&material::name_of(file));
        let look = material::read(&self.registry.read(), &self.project, file);
        Some(self.mean(&look.unwrap_or_default()))
    }

    pub fn model(&mut self, path: &str) -> Option<Drawn> {
        let (file, scene) = model::split(path)?;
        let name = model::name_of(path);
        let stamp = self.note(&name);
        let read = || {
            let file = model::name_of(file);
            #[cfg(feature = "tools")]
            let still = match is_packed(&self.project) {
                true => still::unpack(&self.project, &file, scene),
                false => locus_cook::still(&self.project, &file, scene),
            };
            #[cfg(not(feature = "tools"))]
            let still = still::unpack(&self.project, &file, scene);
            Some(Arc::new(still.ok()??))
        };
        let still = self.shared.models.get(&name, stamp, read)?;
        Some((name, still))
    }
}

/// From how near on something is to be shown as it is, in metres.
pub fn near(still: &Still) -> f32 {
    let size = Vec3::from(still.low).distance(still.high.into());
    let error = still.levels.first().map_or(0.0, |level| level.error);
    (size / LARGE).max(error) / BLUR
}

impl Sketch {
    /// Adds a model at some places.
    pub fn stand(
        &mut self,
        (name, still): &Drawn,
        color: Option<Vec3>,
        places: impl IntoIterator<Item = Affine3A>,
        // How far off it may be, in metres.
        error: f32,
    ) {
        /// Triangles that a small thing may have before its pictures are the better choice.
        const FEW: usize = 300;
        // As `model::read` has it above all nodes.
        let turned = Affine3A::from_rotation_y(std::f32::consts::PI);
        let size = Vec3::from(still.low).distance(still.high.into());
        for at in places {
            let scale = at.matrix3.x_axis.length();
            let size = size * scale;
            if size < error {
                continue;
            }
            let fits = |level: &&Simple| level.error * scale <= error;
            let level = (still.levels.iter().rev().find(fits)).or(still.levels.first());
            let is_small = size < error * LARGE;
            let is_much = level.is_none_or(|level| level.indices.len() / 3 > FEW);
            if still.views.is_some() && (still.is_leafy || is_small && is_much) {
                let (_, mold) = (self.pictures.entry(name.clone()))
                    .or_insert_with(|| (still.clone(), Mold::default()));
                mold.cross(still, at * turned);
            } else if let Some(level) = level {
                self.colored.add(level, at * turned, color);
            }
        }
    }

    pub fn finish(self) -> Meshes {
        let mut meshes = Vec::new();
        if !self.colored.indices.is_empty() {
            meshes.push((None, self.colored.finish()));
        }
        for (name, (still, mold)) in self.pictures {
            meshes.push((Some((name, still)), mold.finish()));
        }
        meshes
    }
}
