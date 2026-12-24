//! Terrain: an entity whose ground is a file of heights, with up to four surfaces painted on it. All cameras see it at once,
//! each with fine squares near it and wide ones far away; bodies and commands meet the heights themselves.
//!
//! The files are read and worked up beside the game. `settle` waits for them, as `model::settle` does for models.

mod brush;
mod field;
mod files;
mod pictures;
pub mod scatter;
mod upload;

use std::collections::BTreeSet;
use std::path::Path;

use avian3d::prelude::Collider;
use bevy::asset::embedded_asset;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, VisibilityRange};
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::mesh::{Indices, MeshTag, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use image::RgbaImage;
use locus_protocol::{Hit, Level};
use rayon::prelude::*;

use bevy_transform_interpolation::NoTransformEasing;

use crate::cameras::place;
use crate::graph::told;
use crate::ids::SceneId;
use crate::material::{self, MaterialFile, Pictures};
use crate::model::ASSETS;
use crate::script::{Project, inside};
use crate::{execute, model, server, shape};
pub use brush::{Along, sculpt, waits};
use field::Field;
use files::{Files, Raster, SQUARE};
pub use files::{Squares, put, save};
use upload::{Upload, Uploads};

/// As many surfaces as a picture has colours to say how much there is of each.
const LAYERS: usize = 4;

/// Ground with hills. Its middle is at the entity's place, and its lowest possible point `depth` below. With a `Solid` that
/// is `AsSeen` one walks on it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Terrain {
    /// A square picture in `assets/`: a grey PNG of 16 bits, or .raw or .r16 with nothing but numbers of 16 bits. White is
    /// high, the upper edge is at the back (-Z). Best are 2049 or 4097 pixels to a side. Without one it is flat and as high
    /// as the entity, and `sculpt` makes one.
    pub heights: String,
    /// Along X and Z, in metres.
    pub size: Vec2,
    /// How high white is above black, in metres.
    pub height: f32,
    /// How far black is below the entity, in metres: so deep one can dig. `sculpt` gives a flat terrain a quarter of its
    /// `height`.
    pub depth: f32,
    /// At most four.
    pub surfaces: Vec<Layer>,
    /// A square picture in `assets/` that says how much of which surface is where: red the first, green the second, blue the
    /// third, alpha the fourth. Without one all is the first.
    pub weights: String,
}

/// What ground looks like. Its pictures are square and repeat; steep places are seen from the side.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Layer {
    /// A material file, such as "materials/moss.material.json", as walls have. It takes the place of all that follows. Of it
    /// count the colour, normal, roughness and occlusion, and the width of its `tile`.
    pub material: String,
    /// Pictures in `assets/`, or nothing.
    pub color: String,
    /// Its green is up, as Blender and glTF have it.
    pub normal: String,
    pub roughness: String,
    /// The colour is multiplied by this, and the roughness by that.
    pub tint: Color,
    pub rough: f32,
    /// How many metres one picture covers.
    pub tile: f32,
}

impl Default for Terrain {
    fn default() -> Self {
        Self {
            heights: String::new(),
            size: Vec2::splat(1024.0),
            height: 200.0,
            // Not more, as scenes leave out what is as here: the ground of those from before would sink.
            depth: 0.0,
            surfaces: vec![Layer {
                tint: Color::srgb(0.42, 0.45, 0.3),
                ..default()
            }],
            weights: String::new(),
        }
    }
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            material: String::new(),
            color: String::new(),
            normal: String::new(),
            roughness: String::new(),
            tint: Color::WHITE,
            rough: 0.95,
            tile: 4.0,
        }
    }
}

impl Terrain {
    /// How high above the entity a height of its picture is, which goes from 0 to 1.
    fn metres(&self, share: f32) -> f32 {
        share * self.height - self.depth
    }

    fn share(&self, metres: f32) -> f32 {
        ((metres + self.depth) / self.height).clamp(0.0, 1.0)
    }
}

pub fn check_terrain(terrain: &mut Terrain) -> Result<(), String> {
    if terrain.size.min_element() <= 0.0 || terrain.height < 0.0 {
        return Err("a terrain's size is above zero, and its height not below".into());
    }
    if !(0.0..=terrain.height).contains(&terrain.depth) {
        return Err("a terrain's depth is a part of its height: from 0 to as much as that".into());
    }
    if !(1..=LAYERS).contains(&terrain.surfaces.len()) {
        return Err(format!("a terrain has 1 to {LAYERS} surfaces"));
    }
    if (terrain.surfaces.iter()).any(|layer| layer.tile <= 0.0 || layer.rough < 0.0) {
        return Err("a surface's tile is above zero, and its rough not below".into());
    }
    let mut named = terrain.surfaces.iter().map(|surface| &surface.material);
    if !named.all(|file| file.is_empty() || material::is_file(file)) {
        return Err(format!(
            "a surface's material is a file inside the project's assets directory that ends in {}, such as \"materials/moss{0}\"",
            material::ENDING
        ));
    }
    match files(terrain).all(|file| inside(Path::new(file))) {
        true => Ok(()),
        false => Err(
            "a terrain's pictures are files inside the project's assets directory, such as \"hills/heights.png\"".into(),
        ),
    }
}

/// The files that a terrain names.
fn files(terrain: &Terrain) -> impl Iterator<Item = &str> {
    let of_layers = (terrain.surfaces.iter())
        .flat_map(|layer| [&layer.color, &layer.normal, &layer.roughness].map(String::as_str));
    [&*terrain.heights, &*terrain.weights]
        .into_iter()
        .chain(of_layers)
        .filter(|file| !file.is_empty())
}

impl Layer {
    /// The same as a material file would say it, so that there is one kind of surface from here on.
    fn look(&self) -> MaterialFile {
        MaterialFile {
            pictures: Pictures {
                color: self.color.clone(),
                normal: self.normal.clone(),
                roughness: self.roughness.clone(),
                ..default()
            },
            base_color: self.tint,
            roughness: Some(self.rough),
            tile: Vec2::splat(self.tile),
            ..default()
        }
    }
}

/// A terrain with what its surfaces are made of, and the versions of all their pictures and its own.
#[derive(Clone, PartialEq)]
struct Version(Terrain, Vec<MaterialFile>, Vec<u64>);

impl Version {
    /// With what is wrong with a material file, in whose place there is a plain look.
    fn now(terrain: &Terrain, world: &mut World) -> (Self, Option<String>) {
        let project = world.resource::<Project>().0.clone();
        let assets = project.join("assets");
        let registry = world.resource::<AppTypeRegistry>().clone();
        let mut known = world.resource_mut::<Files>();
        let mut looks = Vec::new();
        let mut trouble = None;
        for layer in &terrain.surfaces {
            looks.push(match &*layer.material {
                "" => layer.look(),
                file => {
                    // It is watched from now on, right or wrong.
                    known.version(&assets, file);
                    let read = material::read(&registry.read(), &project, file);
                    read.unwrap_or_else(|error| {
                        trouble = Some(told(file, &error));
                        MaterialFile::default()
                    })
                }
            });
        }
        let own = [&*terrain.heights, &*terrain.weights].into_iter();
        let pictures = own.chain(looks.iter().flat_map(MaterialFile::files));
        let versions = pictures
            .filter(|file| !file.is_empty())
            .map(|file| known.version(&assets, file))
            .collect();
        (Self(terrain.clone(), looks, versions), trouble)
    }
}

/// A terrain that is being read. The one before stays until then.
#[derive(Component)]
struct Coming(Version, Task<Result<Read, String>>);

/// What is read and worked up beside the game.
struct Read {
    field: Field,
    heights: Image,
    slopes: Image,
    weights: Image,
    colors: Image,
    normals: Image,
    painted: RgbaImage,
    /// Of all tiles, along X first.
    tiles: Vec<Aabb>,
}

/// A terrain ready to be shown. It stays as its files or their drafts are.
pub struct Land {
    key: u64,
    version: Version,
    pub field: Field,
    /// The weights, for what grows on one surface alone.
    painted: RgbaImage,
    material: Handle<GroundMaterial>,
    heights: Handle<Image>,
    slopes: Handle<Image>,
    weights: Handle<Image>,
    /// A tile's grid, for each level.
    grids: Vec<Handle<Mesh>>,
    reach: Reach,
    tiles: Vec<Aabb>,
}

impl Land {
    fn has(&self, surface: u32) -> bool {
        (surface as usize) < self.version.1.len()
    }

    /// How much of the ground at a place is one of its surfaces.
    fn share(&self, place: Vec2, surface: u32) -> f32 {
        let side = self.painted.width();
        let texel = ((place / self.field.size + 0.5) * side as f32).as_uvec2();
        let texel = texel.min(UVec2::splat(side - 1));
        let weights = &self.painted.get_pixel(texel.x, texel.y).0[..self.version.1.len()];
        let all: f32 = weights.iter().copied().map(f32::from).sum();
        let own = weights.get(surface as usize).copied().unwrap_or(0);
        f32::from(own) / all.max(1.0)
    }
}

/// Those in use and some more: every start and stop of the game puts the same terrain on new entities, and undo brings the
/// one before back.
#[derive(Resource, Default)]
pub struct Lands {
    all: Vec<Land>,
    next: u64,
}

impl Lands {
    pub fn get(&self, ground: &Ground) -> Option<&Land> {
        self.all.iter().find(|land| land.key == ground.0)
    }

    /// Takes the heights as their file has them now. They differ by less than anyone sees.
    fn round(&mut self, file: &str, raster: &Raster) {
        for land in &mut self.all {
            let terrain = &land.version.0;
            if terrain.heights == file {
                let values = raster.values.iter().map(|value| terrain.metres(*value));
                land.field.set(0, 0, values);
            }
        }
    }
}

/// Which of the lands this entity shows.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Ground(u64);

/// A piece of the picture of a terrain. Only the renderer sees it as it is.
#[derive(Component)]
pub struct Tile(usize);

type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundLook>;

/// As in ground.wesl.
#[derive(ShaderType, Clone, Copy, Debug)]
struct Numbers {
    tints: [Vec4; LAYERS],
    tiles: Vec4,
    size: Vec2,
    cells: u32,
    cells_of_tile: u32,
    reach: f32,
    room: f32,
    levels: u32,
    layers: u32,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundLook {
    #[uniform(100)]
    numbers: Numbers,
    #[texture(101, sample_type = "float", filterable = false)]
    heights: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    slopes: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    weights: Handle<Image>,
    #[texture(106, dimension = "2d_array")]
    #[sampler(107)]
    colors: Handle<Image>,
    #[texture(108, dimension = "2d_array")]
    normals: Handle<Image>,
}

const SHADER: &str = "embedded://locus_engine/terrain/ground.wesl";

impl MaterialExtension for GroundLook {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "terrain/ground.wesl");
    app.add_plugins((
        MaterialPlugin::<GroundMaterial>::default(),
        upload::plugin,
        scatter::plugin,
    ))
    .init_resource::<Lands>()
    .init_resource::<Files>()
    .add_systems(PreUpdate, files::watch.before(execute::work))
    .add_systems(Update, |world: &mut World| {
        settle(world);
    })
    .add_observer(|terrain: On<Insert<Terrain>>, mut commands: Commands| {
        commands.entity(terrain.entity).queue_silenced(begin);
    })
    .add_observer(|terrain: On<Remove<Terrain>>, mut commands: Commands| {
        commands
            .entity(terrain.entity)
            .queue_silenced(|mut entity: EntityWorldMut| {
                entity.remove::<(Coming, Ground, NoTransformEasing)>();
                let id = entity.id();
                entity.world_scope(|world| {
                    clear(world, id);
                    shape::harden_below(world, id);
                });
            });
    });
}

/// What of a scene was not saved is gone with it.
pub fn forget(world: &mut World) {
    world.resource_mut::<Files>().forget();
}

fn begin(mut entity: EntityWorldMut) {
    let Some(terrain) = entity.get::<Terrain>().cloned() else {
        return;
    };
    entity.remove::<Coming>();
    let (version, trouble) = entity.world_scope(|world| Version::now(&terrain, world));
    let lands = &entity.world().resource::<Lands>().all;
    let known = match &trouble {
        None => lands.iter().find(|land| land.version == version),
        // As it was when all was well.
        Some(_) => lands.iter().rfind(|land| land.version.0 == terrain),
    };
    if let Some(error) = trouble {
        let then = match known {
            Some(_) => "The ground stays as it was",
            None => "Until it is right that surface is plain",
        };
        let error = format!("{error}. {then}");
        server::say(entity.world(), Level::Error, "terrain", error);
    }
    if let Some(key) = known.map(|land| land.key) {
        let id = entity.id();
        entity.world_scope(|world| show(world, id, key));
        return;
    }
    let files = entity.world().resource::<Files>();
    let drafts = [&terrain.heights, &terrain.weights].map(|file| files.draft(file).cloned());
    let project = entity.world().resource::<Project>().0.clone();
    let support = entity
        .world()
        .get_resource::<CompressedImageFormatSupport>();
    let support = support.map_or(CompressedImageFormats::NONE, |support| support.0);
    let looks = version.1.clone();
    let work = async move { read(&terrain, &looks, drafts, &project, support) };
    let task = AsyncComputeTaskPool::get().spawn(work);
    entity.insert(Coming(version, task));
}

/// Reads a terrain anew if something that it is made of has changed.
fn renew(mut entity: EntityWorldMut) {
    let Some(terrain) = entity.get::<Terrain>().cloned() else {
        return;
    };
    let (now, _) = entity.world_scope(|world| Version::now(&terrain, world));
    let lands = entity.world().resource::<Lands>();
    let land = entity.get::<Ground>().and_then(|ground| lands.get(ground));
    let coming = entity.get::<Coming>().map(|coming| &coming.0);
    if coming.or(land.map(|land| &land.version)) != Some(&now) {
        begin(entity);
    }
}

fn read(
    terrain: &Terrain,
    looks: &[MaterialFile],
    [heights, weights]: [Option<Raster>; 2],
    project: &Path,
    support: CompressedImageFormats,
) -> Result<Read, String> {
    let assets = project.join(ASSETS);
    let heights = match (heights, &*terrain.heights) {
        (Some(draft), _) => Some(draft.values),
        (None, "") => None,
        (None, file) => Some(field::read(&assets.join(file))?),
    };
    let field = match heights {
        None => Field::flat(terrain.size),
        Some(mut heights) => {
            heights
                .iter_mut()
                .for_each(|height| *height = terrain.metres(*height));
            Field::new(heights, terrain.size)
        }
    };
    // Here, and not when the first body needs it.
    field.collider();
    let weights = match (weights, &*terrain.weights) {
        (Some(draft), _) => {
            let bytes = draft.values.into_iter().map(Raster::byte).collect();
            RgbaImage::from_raw(draft.side, draft.side, bytes).expect("a square")
        }
        (None, "") => RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 0])),
        (None, file) => pictures::read_weights(file, &assets)?,
    };
    let [colors, normals] = pictures::of_layers(looks, project, support)?;
    let across = field.cells / field.tile;
    Ok(Read {
        heights: pictures::of_heights(&field),
        slopes: pictures::of_slopes(&field),
        weights: pictures::of_weights(weights.clone()),
        painted: weights,
        colors,
        normals,
        tiles: (0..across * across)
            .into_par_iter()
            .map(|index| tile_box(&field, uvec2(index % across, index / across)))
            .collect(),
        field,
    })
}

/// The box around a tile, by its place among the others.
fn tile_box(field: &Field, tile: UVec2) -> Aabb {
    let step = field.step();
    let from = tile * field.tile;
    let to = from + field.tile;
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for z in from.y..=to.y {
        for x in from.x..=to.x {
            let height = field.height(x as i32, z as i32);
            (low, high) = (low.min(height), high.max(height));
        }
    }
    let [from, to] = [from, to].map(|at| at.as_vec2() * step - field.size / 2.0);
    Aabb::from_min_max(vec3(from.x, low, from.y), vec3(to.x, high, to.y))
}

/// From how far to how far each level is seen. The shader slides corners to the next level within these distances, and that
/// takes more way than a tile is wide.
struct Reach {
    ranges: Vec<VisibilityRange>,
    /// How far the nearest squares go.
    near: f32,
    /// How far a corner of a tile can be from its middle.
    room: f32,
}

/// The room that tiles take, a little more than now, so that not every stroke changes it.
fn room(tiles: &[Aabb]) -> f32 {
    /// In metres.
    const STEP: f32 = 16.0;
    let most = (tiles.iter()).fold(0.0, |most: f32, tile| most.max(tile.half_extents.length()));
    (most / STEP).ceil() * STEP
}

impl Reach {
    fn new(room: f32, levels: u32) -> Self {
        /// The nearest squares go at least this far, in metres.
        const NEAR: f32 = 120.0;
        let near = (room * 3.0).max(NEAR);
        let end = |level: u32| match level + 1 == levels {
            true => f32::INFINITY,
            false => near * (1 << level) as f32,
        };
        let range = |level: u32| VisibilityRange {
            use_aabb: true,
            ..VisibilityRange::abrupt(level.checked_sub(1).map_or(0.0, end), end(level))
        };
        Self {
            ranges: (0..levels).map(range).collect(),
            near,
            room,
        }
    }
}

/// A flat grid of a tile's size, with each corner's number in its place; the shader makes ground of it.
fn grid(cells: u32, step: u32) -> Mesh {
    let side = cells / step + 1;
    let corners = (0..side * side).map(|index| [index % side * step, index / side * step]);
    let places: Vec<[f32; 3]> = corners.map(|[x, z]| [x as f32, 0.0, z as f32]).collect();
    let count = places.len();
    let squares = (0..side * side).filter(|at| at % side != side - 1 && at / side != side - 1);
    let indices = squares
        .flat_map(|at| [at, at + side, at + 1, at + 1, at + side, at + side + 1])
        .collect();
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
        // The renderer hands on what a mesh has; the shader fills both in.
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; count])
        .with_inserted_indices(Indices::U32(indices))
}

fn make(world: &mut World, version: Version, read: Read) -> Land {
    let field = read.field;
    // The widest squares are half a tile.
    let levels = field.tile.ilog2();
    let reach = Reach::new(room(&read.tiles), levels);
    let of = |value: fn(&MaterialFile) -> Vec4| {
        std::array::from_fn::<_, LAYERS, _>(|at| version.1.get(at).map_or(Vec4::ONE, value))
    };
    let numbers = Numbers {
        tints: of(|look| {
            let plain = look.plain();
            let tint = plain.base_color.to_linear().to_vec3();
            tint.extend(plain.perceptual_roughness)
        }),
        tiles: Vec4::from(of(|look| Vec4::splat(look.tile.x)).map(|tile| tile.x)),
        size: field.size,
        cells: field.cells,
        cells_of_tile: field.tile,
        reach: reach.near,
        room: reach.room,
        levels,
        layers: version.1.len() as u32,
    };
    let mut images = world.resource_mut::<Assets<Image>>();
    let [heights, slopes, weights] =
        [read.heights, read.slopes, read.weights].map(|picture| images.add(picture));
    let look = GroundLook {
        numbers,
        heights: heights.clone(),
        slopes: slopes.clone(),
        weights: weights.clone(),
        colors: images.add(read.colors),
        normals: images.add(read.normals),
    };
    let base = StandardMaterial {
        // Earth and stone shine less than plastic.
        reflectance: 0.3,
        ..default()
    };
    let material = (world.resource_mut::<Assets<GroundMaterial>>()).add(GroundMaterial {
        base,
        extension: look,
    });
    let mut lands = world.resource_mut::<Lands>();
    lands.next += 1;
    let key = lands.next;
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    Land {
        key,
        version,
        material,
        heights,
        slopes,
        weights,
        grids: (0..levels)
            .map(|level| meshes.add(grid(field.tile, 1 << level)))
            .collect(),
        reach,
        tiles: read.tiles,
        painted: read.painted,
        field,
    }
}

/// Takes the tiles away.
fn clear(world: &mut World, entity: Entity) {
    let children = world.get::<Children>(entity).into_iter().flatten().copied();
    let tiles: Vec<Entity> = children
        .filter(|child| world.get::<Tile>(*child).is_some())
        .collect();
    for tile in tiles {
        world.despawn(tile);
    }
}

fn show(world: &mut World, entity: Entity, key: u64) {
    clear(world, entity);
    let ground = Ground(key);
    let land = (world.resource::<Lands>().get(&ground)).expect("those in use are kept");
    let across = (land.field.cells / land.field.tile) as usize;
    let mut tiles = Vec::new();
    for (index, aabb) in land.tiles.iter().enumerate() {
        for (level, (grid, range)) in land.grids.iter().zip(&land.reach.ranges).enumerate() {
            let tag = (index % across) | ((index / across) << 8) | (level << 16);
            tiles.push((
                Tile(index),
                ChildOf(entity),
                Mesh3d(grid.clone()),
                MeshMaterial3d(land.material.clone()),
                MeshTag::new(tag as u32),
                *aabb,
                NoAutoAabb,
                range.clone(),
            ));
        }
    }
    world.spawn_batch(tiles);
    // As the body that it mostly is it does not move. To ease it would have all below it placed anew in every frame.
    (world.entity_mut(entity)).insert((ground, NoTransformEasing));
    shape::harden_below(world, entity);
    world.resource_mut::<model::Looks>().given += 1;
}

/// Shows what changed in squares of drafts, wherever they are in use.
fn spread(world: &mut World, squares: &[(&str, [u32; 2])]) {
    let mut coming = world.query::<(Entity, &Coming)>();
    let names = |terrain: &Terrain| {
        (squares.iter()).any(|(file, _)| [&*terrain.heights, &*terrain.weights].contains(file))
    };
    let begun: Vec<Entity> = (coming.iter(world))
        .filter(|(_, coming)| names(&coming.0.0))
        .map(|(entity, _)| entity)
        .collect();
    for entity in begun {
        // It reads the draft as it was before.
        begin(world.entity_mut(entity));
    }
    world.resource_scope(|world, files: Mut<Files>| {
        let mut lands = std::mem::take(&mut world.resource_mut::<Lands>().all);
        for land in &mut lands {
            let of = |name: &str| -> Vec<[u32; 2]> {
                let squares = squares.iter().filter(|(file, _)| *file == name);
                squares.map(|(_, at)| *at).collect()
            };
            let (heights, weights) = (of(&land.version.0.heights), of(&land.version.0.weights));
            if !weights.is_empty() {
                let draft = files.draft(&land.version.0.weights);
                paint(world, land, draft.expect("just painted"), &weights);
            }
            if !heights.is_empty() {
                let draft = files.draft(&land.version.0.heights);
                raise(world, land, draft.expect("just sculpted"), &heights);
            }
        }
        world.resource_mut::<Lands>().all = lands;
    });
    // Tiles that no longer fit their ranges, which `raise` has made anew.
    let lands = world.resource::<Lands>();
    let stale = |ground: &Ground, tiles: &Children| {
        let land = lands.get(ground)?;
        let first = tiles
            .iter()
            .find_map(|tile| world.get::<VisibilityRange>(tile))?;
        (*first != land.reach.ranges[0]).then_some(land.key)
    };
    let mut grounds = world
        .try_query::<(Entity, &Ground, &Children)>()
        .expect("known");
    let stale: Vec<(Entity, u64)> = (grounds.iter(world))
        .filter_map(|(entity, ground, tiles)| Some((entity, stale(ground, tiles)?)))
        .collect();
    for (entity, key) in stale {
        show(world, entity, key);
    }
}

fn send(
    world: &mut World,
    picture: &Handle<Image>,
    square: [u32; 2],
    texels: impl FnOnce() -> Vec<u8>,
) {
    if let Some(mut uploads) = world.get_resource_mut::<Uploads>() {
        uploads.0.push(Upload {
            picture: picture.clone(),
            from: UVec2::from(square) * SQUARE,
            side: SQUARE,
            texels: texels(),
        });
    }
}

/// The entities that show a land.
fn showing(world: &mut World, key: u64) -> Vec<Entity> {
    let mut grounds = world.query::<(Entity, &Ground)>();
    let showing = (grounds.iter(world)).filter(|(_, ground)| ground.0 == key);
    showing.map(|(entity, _)| entity).collect()
}

/// The ground under squares of a picture whose texels are so far from one another, and a texel around them.
fn under(squares: &[[u32; 2]], step: Vec2, size: Vec2) -> Vec<Rect> {
    let ground = |square: &[u32; 2]| {
        let from = UVec2::from(*square) * SQUARE;
        let [from, to] = [from.as_vec2() - 1.0, (from + SQUARE).as_vec2() + 1.0]
            .map(|at| at * step - size / 2.0);
        Rect::from_corners(from, to)
    };
    squares.iter().map(ground).collect()
}

fn paint(world: &mut World, land: &mut Land, draft: &Raster, squares: &[[u32; 2]]) {
    for square in squares {
        let from = UVec2::from(*square) * SQUARE;
        let weight = |x: u32, z: u32| {
            let at = (from + uvec2(x, z)).min(UVec2::splat(draft.side - 1));
            std::array::from_fn(|part| Raster::byte(draft.at(at.x, at.y)[part]))
        };
        send(world, &land.weights, *square, || {
            pictures::weights_from(SQUARE, weight)
        });
        let to = (from + SQUARE).min(UVec2::splat(land.painted.width()));
        for z in from.y..to.y {
            for x in from.x..to.x {
                let new = image::Rgba(weight(x - from.x, z - from.y));
                land.painted.put_pixel(x, z, new);
            }
        }
    }
    let size = land.field.size;
    let changed = under(squares, size / draft.side as f32, size);
    for entity in showing(world, land.key) {
        scatter::follow(world, entity, land, &changed, scatter::Why::Painted);
    }
}

fn raise(world: &mut World, land: &mut Land, draft: &Raster, squares: &[[u32; 2]]) {
    let terrain = &land.version.0;
    let field = &mut land.field;
    let side = field.cells + 1;
    for square in squares {
        let from = UVec2::from(*square) * SQUARE;
        let to = (from + SQUARE).min(UVec2::splat(side));
        for z in from.y..to.y {
            let row = (from.x..to.x).map(|x| terrain.metres(draft.at(x, z)[0]));
            field.set(from.x, z, row);
        }
    }
    // The slope at the edge of a square depends on the one beside it.
    let last = (side - 1) / SQUARE;
    let around = |[x, z]: &[u32; 2]| {
        let near = |at: u32| at.saturating_sub(1)..=(at + 1).min(last);
        let (x, z) = (near(*x), near(*z));
        z.flat_map(move |z| x.clone().map(move |x| [x, z]))
    };
    let sloped: BTreeSet<[u32; 2]> = squares.iter().flat_map(around).collect();
    for square in squares {
        let from = UVec2::from(*square) * SQUARE;
        send(world, &land.heights, *square, || {
            pictures::heights_from(field, from, SQUARE)
        });
    }
    for square in sloped {
        let from = UVec2::from(square) * SQUARE;
        send(world, &land.slopes, square, || {
            pictures::slopes_from(field, from, SQUARE)
        });
    }

    // Tiles share the heights at their borders.
    let across = field.cells / field.tile;
    let touched = |[x, z]: &[u32; 2]| {
        let tiles = |at: u32| {
            let from = (at * SQUARE).saturating_sub(1) / field.tile;
            from..=((at + 1) * SQUARE / field.tile).min(across - 1)
        };
        let (x, z) = (tiles(*x), tiles(*z));
        z.flat_map(move |z| x.clone().map(move |x| uvec2(x, z)))
    };
    let touched: BTreeSet<[u32; 2]> = (squares.iter())
        .flat_map(touched)
        .map(<[u32; 2]>::from)
        .collect();
    for tile in &touched {
        let [x, z] = *tile;
        land.tiles[(z * across + x) as usize] = tile_box(field, uvec2(x, z));
    }
    let showing = showing(world, land.key);
    let mut boxes = world.query::<(&Tile, &ChildOf, &mut Aabb)>();
    for (Tile(index), of, mut aabb) in boxes.iter_mut(world) {
        let at = [*index as u32 % across, *index as u32 / across];
        if touched.contains(&at) && showing.contains(&of.parent()) {
            *aabb = land.tiles[*index];
        }
    }
    let room = room(&land.tiles);
    if room > land.reach.room {
        land.reach = Reach::new(room, land.grids.len() as u32);
        let mut materials = world.resource_mut::<Assets<GroundMaterial>>();
        if let Some(mut material) = materials.get_mut(&land.material) {
            material.extension.numbers.reach = land.reach.near;
            material.extension.numbers.room = land.reach.room;
        }
    }
    let changed = under(squares, land.field.step(), land.field.size);
    for entity in showing {
        scatter::follow(world, entity, land, &changed, scatter::Why::Raised);
    }
}

/// Shows the terrains that are ready, and what is scattered on them. Whether none is left; what depends on how the scene
/// looks, and each tick, waits for that.
pub fn settle(world: &mut World) -> bool {
    let mut coming = world.query::<(&SceneId, Entity, &mut Coming)>();
    let mut done = Vec::new();
    let mut is_all = true;
    for (id, entity, mut terrain) in coming.iter_mut(world) {
        match block_on(poll_once(&mut terrain.1)) {
            Some(read) => done.push((id.0, entity, read)),
            None => is_all = false,
        }
    }
    done.sort_unstable_by_key(|(id, ..)| *id);
    for (_, entity, read) in done {
        let mut terrain = world.entity_mut(entity);
        let Coming(version, _) = terrain.take::<Coming>().expect("it was there");
        match read {
            Ok(read) => {
                let land = make(world, version, read);
                let key = land.key;
                world.resource_mut::<Lands>().all.push(land);
                show(world, entity, key);
                tidy(world);
            }
            Err(error) => error!("a terrain is not shown: {error}"),
        }
    }
    scatter::settle(world);
    is_all
}

/// Drops the lands that nothing shows, but for the last ones.
fn tidy(world: &mut World) {
    const KEPT: usize = 4;
    let mut grounds = world.query::<&Ground>();
    let used: Vec<u64> = grounds.iter(world).map(|ground| ground.0).collect();
    let lands = &mut world.resource_mut::<Lands>().all;
    let mut idle = lands
        .iter()
        .filter(|land| !used.contains(&land.key))
        .count();
    lands.retain(|land| {
        let goes = idle > KEPT && !used.contains(&land.key);
        idle -= usize::from(goes);
        !goes
    });
}

/// What a body on it touches.
pub fn collider(world: &World, entity: Entity) -> Option<Collider> {
    let ground = world.get::<Ground>(entity)?;
    Some(world.resource::<Lands>().get(ground)?.field.collider())
}

/// Where a line meets a visible terrain first.
pub fn first_hit(world: &mut World, ray: Ray3d) -> Option<Hit> {
    let mut grounds = world.query::<(Entity, &SceneId, &Ground, &InheritedVisibility)>();
    let visible = grounds.iter(world).filter(|(.., visible)| visible.get());
    let lands = world.resource::<Lands>();
    let met = visible.filter_map(|(entity, id, ground, _)| {
        let place = place(world, entity).affine();
        let from = place.inverse();
        // As long as it is, so that distances stay those of the world.
        let direction = from.transform_vector3(*ray.direction);
        let met = lands
            .get(ground)?
            .field
            .ray(from.transform_point3(ray.origin), direction)?;
        let normal = place.matrix3.inverse().transpose() * Vec3A::from(met.normal);
        Some(Hit {
            id: id.0,
            point: ray.get_point(met.distance).into(),
            normal: Vec3::from(normal.normalize()).into(),
            distance: met.distance,
        })
    });
    met.min_by(|a, b| a.distance.total_cmp(&b.distance))
}
