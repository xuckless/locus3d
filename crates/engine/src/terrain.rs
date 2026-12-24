//! Terrain: an entity whose ground is a file of heights, with up to four surfaces painted on it. All cameras see it at once,
//! each with fine squares near it and wide ones far away; bodies and commands meet the heights themselves.
//!
//! The files are read and worked up beside the game. `settle` waits for them, as `model::settle` does for models.

pub mod field;
mod pictures;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use avian3d::prelude::Collider;
use bevy::asset::embedded_asset;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, VisibilityRange};
use bevy::mesh::{Indices, MeshTag, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use locus_protocol::Hit;

use crate::cameras::place;
use crate::ids::SceneId;
use crate::script::{Project, inside};
use crate::{model, shape};
use field::Field;

/// As many surfaces as a picture has colours to say how much there is of each.
const LAYERS: usize = 4;

/// Ground with hills. Its middle is at the entity's place, and its lowest possible point as high. With a `Solid` that is
/// `AsSeen` one walks on it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Terrain {
    /// A square picture in `assets/`: a grey PNG of 16 bits, or .raw or .r16 with nothing but numbers of 16 bits. White is
    /// high, the upper edge is at the back (-Z). Best are 2049 or 4097 pixels to a side. Without one it is flat.
    pub heights: String,
    /// Along X and Z, in metres.
    pub size: Vec2,
    /// How high white is, in metres.
    pub height: f32,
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
            color: String::new(),
            normal: String::new(),
            roughness: String::new(),
            tint: Color::WHITE,
            rough: 0.95,
            tile: 4.0,
        }
    }
}

pub fn check_terrain(terrain: &mut Terrain) -> Result<(), String> {
    if terrain.size.min_element() <= 0.0 || terrain.height < 0.0 {
        return Err("a terrain's size is above zero, and its height not below".into());
    }
    if !(1..=LAYERS).contains(&terrain.surfaces.len()) {
        return Err(format!("a terrain has 1 to {LAYERS} surfaces"));
    }
    if (terrain.surfaces.iter()).any(|layer| layer.tile <= 0.0 || layer.rough < 0.0) {
        return Err("a surface's tile is above zero, and its rough not below".into());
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

/// A terrain with its files as they were when they were read.
#[derive(Clone, PartialEq)]
struct Version(Terrain, Vec<Option<SystemTime>>);

impl Version {
    fn now(terrain: &Terrain, assets: &Path) -> Self {
        let changed = |file: &str| fs::metadata(assets.join(file)).ok()?.modified().ok();
        Self(terrain.clone(), files(terrain).map(changed).collect())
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
    /// Of all tiles, along X first.
    tiles: Vec<Aabb>,
}

/// A terrain ready to be shown.
struct Made {
    field: Arc<Field>,
    material: Handle<GroundMaterial>,
    /// A tile's grid, for each level.
    grids: Vec<Handle<Mesh>>,
    ranges: Vec<VisibilityRange>,
    tiles: Vec<Aabb>,
}

/// Those made last: every start and stop of the game puts the same terrain on new entities.
#[derive(Resource, Default)]
struct Known(Vec<(Version, Arc<Made>)>);

/// The heights of the terrain that this entity shows.
#[derive(Component)]
pub struct Ground(pub Arc<Field>);

/// A piece of the picture of a terrain. Only the renderer sees it as it is.
#[derive(Component)]
pub struct Tile;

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
    app.add_plugins(MaterialPlugin::<GroundMaterial>::default())
        .init_resource::<Known>()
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
                    entity.remove::<(Coming, Ground)>();
                    let id = entity.id();
                    entity.world_scope(|world| {
                        clear(world, id);
                        shape::harden_below(world, id);
                    });
                });
        });
}

fn begin(mut entity: EntityWorldMut) {
    let Some(terrain) = entity.get::<Terrain>().cloned() else {
        return;
    };
    let assets = entity.world().resource::<Project>().0.join("assets");
    let version = Version::now(&terrain, &assets);
    let known = &entity.world().resource::<Known>().0;
    let made = (known.iter()).find_map(|(of, made)| (*of == version).then(|| made.clone()));
    entity.remove::<Coming>();
    let id = entity.id();
    match made {
        Some(made) => entity.world_scope(|world| show(world, id, &made)),
        None => {
            let task = AsyncComputeTaskPool::get().spawn(async move { read(&terrain, assets) });
            entity.insert(Coming(version, task));
        }
    }
}

fn read(terrain: &Terrain, assets: PathBuf) -> Result<Read, String> {
    let field = match &*terrain.heights {
        "" => Field::flat(terrain.size),
        file => {
            let mut heights = field::read(&assets.join(file))?;
            heights
                .iter_mut()
                .for_each(|height| *height *= terrain.height);
            Field::new(heights, terrain.size)
        }
    };
    let [colors, normals] = pictures::of_layers(&terrain.surfaces, &assets)?;
    Ok(Read {
        heights: pictures::of_heights(&field),
        slopes: pictures::of_slopes(&field),
        weights: pictures::of_weights(&terrain.weights, &assets)?,
        colors,
        normals,
        tiles: tiles(&field),
        field,
    })
}

/// The box around each tile.
fn tiles(field: &Field) -> Vec<Aabb> {
    let across = field.cells / field.tile;
    let step = field.step();
    let tile = |index: u32| {
        let from = UVec2::new(index % across, index / across) * field.tile;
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
    };
    (0..across * across).map(tile).collect()
}

/// From how far to how far each level is seen, and how far a corner of a tile can be from its middle. The shader slides
/// corners to the next level within these distances, and that takes more way than a tile is wide.
fn ranges(tiles: &[Aabb], levels: u32) -> (Vec<VisibilityRange>, f32, f32) {
    /// The nearest squares go at least this far, in metres.
    const NEAR: f32 = 120.0;
    let room = tiles
        .iter()
        .map(|tile| tile.half_extents.length())
        .fold(0.0, f32::max);
    let reach = (room * 3.0).max(NEAR);
    let end = |level: u32| match level + 1 == levels {
        true => f32::INFINITY,
        false => reach * (1 << level) as f32,
    };
    let range = |level: u32| VisibilityRange {
        use_aabb: true,
        ..VisibilityRange::abrupt(level.checked_sub(1).map_or(0.0, end), end(level))
    };
    ((0..levels).map(range).collect(), reach, room)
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

fn make(world: &mut World, terrain: &Terrain, read: Read) -> Made {
    let field = read.field;
    // The widest squares are half a tile.
    let levels = field.tile.ilog2();
    let (ranges, reach, room) = ranges(&read.tiles, levels);
    let of = |value: fn(&Layer) -> Vec4| {
        std::array::from_fn::<_, LAYERS, _>(|at| terrain.surfaces.get(at).map_or(Vec4::ONE, value))
    };
    let numbers = Numbers {
        tints: of(|layer| layer.tint.to_linear().to_vec3().extend(layer.rough)),
        tiles: Vec4::from(of(|layer| Vec4::splat(layer.tile)).map(|tile| tile.x)),
        size: field.size,
        cells: field.cells,
        cells_of_tile: field.tile,
        reach,
        room,
        levels,
        layers: terrain.surfaces.len() as u32,
    };
    let mut images = world.resource_mut::<Assets<Image>>();
    let look = GroundLook {
        numbers,
        heights: images.add(read.heights),
        slopes: images.add(read.slopes),
        weights: images.add(read.weights),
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
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    Made {
        material,
        grids: (0..levels)
            .map(|level| meshes.add(grid(field.tile, 1 << level)))
            .collect(),
        ranges,
        tiles: read.tiles,
        field: Arc::new(field),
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

fn show(world: &mut World, entity: Entity, made: &Made) {
    clear(world, entity);
    let across = made.field.cells / made.field.tile;
    let mut tiles = Vec::new();
    for (index, aabb) in made.tiles.iter().enumerate() {
        let index = index as u32;
        for (level, (grid, range)) in made.grids.iter().zip(&made.ranges).enumerate() {
            let tag = (index % across) | ((index / across) << 8) | ((level as u32) << 16);
            tiles.push((
                Tile,
                ChildOf(entity),
                Mesh3d(grid.clone()),
                MeshMaterial3d(made.material.clone()),
                MeshTag::new(tag),
                *aabb,
                NoAutoAabb,
                range.clone(),
            ));
        }
    }
    world.spawn_batch(tiles);
    world.entity_mut(entity).insert(Ground(made.field.clone()));
    shape::harden_below(world, entity);
    world.resource_mut::<model::Looks>().given += 1;
}

/// Shows the terrains that are ready. Whether none is left; what depends on how the scene looks, and each tick, waits for
/// that.
pub fn settle(world: &mut World) -> bool {
    /// So many versions are kept: the one before, for undo, and those of a few terrains.
    const KEPT: usize = 6;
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
                let made = Arc::new(make(world, &version.0, read));
                show(world, entity, &made);
                let known = &mut world.resource_mut::<Known>().0;
                known.push((version, made));
                let old = known.len().saturating_sub(KEPT);
                known.drain(..old);
            }
            Err(error) => error!("a terrain is not shown: {error}"),
        }
    }
    is_all
}

/// What a body on it touches.
pub fn collider(world: &World, entity: Entity) -> Option<Collider> {
    world
        .get::<Ground>(entity)
        .map(|ground| ground.0.collider())
}

/// Where a line meets a visible terrain first.
pub fn first_hit(world: &mut World, ray: Ray3d) -> Option<Hit> {
    let mut grounds = world.query::<(Entity, &SceneId, &Ground, &InheritedVisibility)>();
    let visible = grounds.iter(world).filter(|(.., visible)| visible.get());
    let met = visible.filter_map(|(entity, id, ground, _)| {
        let place = place(world, entity).affine();
        let from = place.inverse();
        // As long as it is, so that distances stay those of the world.
        let direction = from.transform_vector3(*ray.direction);
        let met = ground.0.ray(from.transform_point3(ray.origin), direction)?;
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
