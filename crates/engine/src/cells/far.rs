//! Cells that are not there, as one sees them from far away: the ground, and what stands on it, as one mesh each, with fewer
//! triangles the farther it is. So the land goes on where what is loaded ends. They are made beside the game from what the
//! cells hold, and kept nowhere. Nobody but the eye knows of them. Hierarchical levels of detail,
//! as Unreal's World Partition has them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use bevy::image::{Image, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Affine3A;
use bevy::mesh::{AttributeQuantization, Indices, MeshAttributeCompressionFlags};
use bevy::mesh::{MeshCompressionArgs, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use locus_cook::still::{self, Simple, Still, Views, frame, side};
use locus_protocol::{Components, Id};

use super::{Cell, Known, Reader, Source, Spot, State, Streamed, grids, lookers};
use crate::Screen;
use crate::edit::{History, Records};
use crate::ids::Ids;
use crate::instance::{Placed, Stamp, stamp};
use crate::material::{self, Material, MaterialFile};
use crate::model::{self, ASSETS, Looks, Model};
#[cfg(feature = "tools")]
use crate::player::is_packed;
use crate::script::Project;
use crate::shape::{self, Shape, Surface};
use crate::terrain::scatter::Scatter;
use crate::terrain::{Afar, Drafts, Files, Ground, Terrain};

/// How far off something may be, for each metre that it is away: 0.7 pixels of a picture 1080 high.
const BLUR: f32 = 0.000_55;
/// So far the eye goes, in metres, before anybody looks again which cells have to be finer.
const NEAR: f32 = 4.0;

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

/// What many cells need.
#[derive(Default)]
struct Shared {
    models: Memo<Option<Arc<Still>>>,
    /// The mean colours of pictures.
    pictures: Memo<Vec3>,
}

/// From which version of a cell it was made.
#[derive(Clone)]
enum Of {
    File(Arc<()>),
    Memory(Arc<Records>),
}

impl Of {
    fn now(known: &Known, opened: &Arc<()>) -> Self {
        match &known.source {
            Source::File => Self::File(opened.clone()),
            Source::Memory(records) => Self::Memory(records.clone()),
        }
    }

    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(one), Self::File(other)) => Arc::ptr_eq(one, other),
            (Self::Memory(one), Self::Memory(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

/// A file as it was when it was read: itself, and how often it had been sculpted since.
type Print = (Stamp, Option<u64>);

/// A model that is shown as its pictures, by its name.
type Drawn = (String, Arc<Still>);

/// What was made of a cell.
struct Made {
    /// The names of the models that it shows pictures of, and nothing for its colours.
    meshes: Vec<(Option<Drawn>, Mesh)>,
    /// By their names in the project.
    files: BTreeMap<String, Print>,
}

/// A cell from far away.
struct Seen {
    of: Of,
    ring: u32,
    files: BTreeMap<String, Print>,
    /// One of them has changed.
    is_old: bool,
    entity: Entity,
}

/// What decides which cells are seen, and how: what is there, the grids, and where the eye is, to a few metres.
type Moment = (u64, Vec<(Id, Mat4)>, IVec3);

#[derive(Resource, Default)]
pub struct Distance {
    shared: Arc<Shared>,
    seen: BTreeMap<Spot, Seen>,
    coming: BTreeMap<Spot, (Of, u32, Task<Made>)>,
    /// Whose files are looked at next.
    next: Option<Spot>,
    /// For what all has been made and shown.
    done: Option<Moment>,
    /// What colours are shown with.
    plain: Option<Handle<StandardMaterial>>,
    /// Of the models that are shown as pictures.
    drawn: BTreeMap<String, (Arc<Still>, Handle<StandardMaterial>)>,
}

impl Distance {
    /// What was made of changes that are in the files now is made of those.
    pub fn mark_saved(&mut self, before: &super::Store) {
        for (spot, seen) in &mut self.seen {
            if let Some(known) = before.cells.get(spot)
                && seen.of.is(&Of::now(known, &before.opened))
            {
                seen.of = Of::File(before.opened.clone());
            }
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Distance>().add_systems(
        Update,
        (|world: &mut World| {
            settle(world);
        })
        .run_if(|screen: Res<Screen>| matches!(*screen, Screen::Window | Screen::Editor)),
    );
}

/// When other cells take the place of those that there were, as a saved game's: what was seen of any that is not the same is
/// gone at once, and made anew.
pub fn forget_others(world: &mut World) {
    world.resource_scope(|world, mut distance: Mut<Distance>| {
        let store = &world.resource::<Streamed>().store;
        let is_same = |spot: &Spot, of: &Of| {
            (store.cells.get(spot)).is_some_and(|known| of.is(&Of::now(known, &store.opened)))
        };
        distance.coming.retain(|spot, (of, ..)| is_same(spot, of));
        let others = (distance.seen).extract_if(.., |spot, seen| !is_same(spot, &seen.of));
        let others: Vec<Entity> = others.map(|(_, seen)| seen.entity).collect();
        for entity in others {
            world.despawn(entity);
        }
        distance.done = None;
    });
}

/// How often the distance has doubled since the `reach`. One that is shown changes only when it is well past the border.
fn ring(far: f32, reach: f32, now: Option<u32>) -> u32 {
    const SLACK: f32 = 0.1;
    let exact = (far / reach).max(1.0).log2();
    match now {
        Some(now) if (now as f32 - SLACK..now as f32 + 1.0 + SLACK).contains(&exact) => now,
        _ => exact as u32,
    }
}

/// Makes and shows what is missing. Whether nothing is.
pub fn settle(world: &mut World) -> bool {
    /// So many are made at once.
    const AT_ONCE: usize = 16;
    let grids = grids(world);
    if grids.is_empty() && world.resource::<Distance>().seen.is_empty() {
        return true;
    }
    let eye = lookers(world)[0];
    let places = grids.iter().map(|(id, _, at)| (*id, at.to_matrix()));
    let revision = world.resource::<History>().revision;
    let moment = (revision, places.collect(), (eye / NEAR).as_ivec3());
    world.resource_scope(|world, mut distance: Mut<Distance>| {
        let distance = &mut *distance;
        take(world, distance);
        look_after(world, distance);
        if distance.done.as_ref() == Some(&moment) {
            return true;
        }
        let streamed = world.resource::<Streamed>();
        let opened = &streamed.store.opened;
        let (mut wanted, mut places) = (Vec::new(), BTreeMap::new());
        for (id, cells, place) in grids {
            let from = place.affine().inverse().transform_point3(eye).xz();
            for spot in streamed.store.of_cells(id) {
                let known = &streamed.store.cells[spot];
                let middle = Cell::middle(spot.1, cells.size);
                let beside = (from - middle.xz()).abs() - cells.size / 2.0;
                let far = beside.max(Vec2::ZERO).length();
                let seen = distance.seen.get(spot);
                let ring = ring(far, cells.reach, seen.map(|seen| seen.ring));
                let of = Of::now(known, opened);
                let is_away = !matches!(streamed.states.get(spot), Some(State::Here(_)));
                // While it is there it is not looked at, and may change with each tick.
                let is_right = seen.is_some_and(|seen| {
                    !is_away || seen.of.is(&of) && seen.ring == ring && !seen.is_old
                });
                // One just made, which was never put away.
                let is_known =
                    !matches!(&known.source, Source::Memory(records) if records.is_empty());
                if !is_right && is_known && far > 0.0 {
                    wanted.push((!is_away, far, *spot, of, ring, cells.reach));
                }
                let place = place.affine() * Affine3A::from_translation(middle);
                places.insert(*spot, (is_away, place));
            }
        }
        (distance.coming).retain(|spot, _| places.contains_key(spot));
        distance.seen.retain(|spot, seen| {
            let stays = places.contains_key(spot);
            if !stays {
                world.despawn(seen.entity);
            }
            stays
        });
        let mut is_still = wanted.is_empty() && distance.coming.is_empty();
        for (spot, seen) in &distance.seen {
            let (is_away, place) = places[spot];
            let is_shown = is_away || !is_whole(world, *spot);
            put(world, seen.entity, place, is_shown);
            is_still &= is_shown == is_away;
        }
        distance.done = is_still.then_some(moment);
        wanted.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).expect("numbers"));
        let is_all = !wanted.iter().any(|(is_here, ..)| !is_here);
        for (_, _, spot, of, ring, reach) in wanted {
            if distance.coming.len() >= AT_ONCE {
                break;
            }
            let comes = |(of_it, its_ring, _): &(Of, u32, _)| of_it.is(&of) && *its_ring == ring;
            if distance.coming.get(&spot).is_some_and(comes) {
                continue;
            }
            let maker = Maker {
                reader: Reader::new(world, &world.resource::<Streamed>().store, spot),
                drafts: world.resource::<Files>().drafts(),
                shared: distance.shared.clone(),
                ring,
                // The nearest that one can come to it before there is a finer one.
                error: reach * BLUR * (1 << ring) as f32,
                files: default(),
            };
            let task = AsyncComputeTaskPool::get().spawn(async move { maker.make() });
            distance.coming.insert(spot, (of, ring, task));
        }
        is_all
    })
}

/// Whether all of a cell that is there is shown: its ground comes later than its entities.
fn is_whole(world: &World, spot: Spot) -> bool {
    let id = world.resource::<Streamed>().store.cells[&spot].id;
    let cell = world.resource::<Ids>().get(id);
    let below = cell.and_then(|cell| world.get::<Children>(cell));
    below.into_iter().flatten().all(|entity| {
        let is_ground = world.get::<Terrain>(*entity).is_some();
        (!is_ground || world.get::<Ground>(*entity).is_some())
            && (world.get::<Model>(*entity).is_none() || !model::is_loading(world, *entity))
    })
}

fn put(world: &mut World, entity: Entity, place: Affine3A, is_shown: bool) {
    let mut entity = world.entity_mut(entity);
    let shown = match is_shown {
        true => Visibility::Visible,
        false => Visibility::Hidden,
    };
    if let Some(mut now) = entity.get_mut::<Visibility>() {
        now.set_if_neq(shown);
    }
    if let Some(mut now) = entity.get_mut::<Transform>() {
        now.set_if_neq(Transform::from_matrix(place.into()));
    }
}

/// Shows those that are ready, in place of what they were before.
fn take(world: &mut World, distance: &mut Distance) {
    let mut done = Vec::new();
    for (spot, (.., task)) in &mut distance.coming {
        if let Some(made) = block_on(poll_once(task)) {
            done.push((*spot, made));
        }
    }
    for (spot, Made { meshes, files }) in done {
        let (of, ring, _) = distance.coming.remove(&spot).expect("just seen");
        let entity = world.spawn((Transform::default(), Visibility::Hidden)).id();
        for (picture, mesh) in meshes {
            let material = match picture {
                None => (distance.plain.get_or_insert_with(|| plain(world))).clone(),
                Some((name, still)) => drawn(world, &mut distance.drawn, name, still),
            };
            let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
            let look = (Mesh3d(mesh), MeshMaterial3d(material));
            world.spawn((look, Transform::default(), ChildOf(entity)));
        }
        let seen = Seen {
            of,
            ring,
            files,
            is_old: false,
            entity,
        };
        if let Some(old) = distance.seen.insert(spot, seen) {
            world.despawn(old.entity);
        }
        world.resource_mut::<Looks>().given += 1;
    }
}

/// Sees to it that a cell of whose files one has changed is made anew. A few at a time, as there may be thousands.
fn look_after(world: &mut World, distance: &mut Distance) {
    const AT_A_TIME: usize = 8;
    let from = distance
        .next
        .map_or(std::ops::Bound::Unbounded, std::ops::Bound::Excluded);
    let project = &world.resource::<Project>().0;
    let files = world.resource::<Files>();
    let mut last = None;
    for (spot, seen) in (distance.seen)
        .range_mut((from, std::ops::Bound::Unbounded))
        .take(AT_A_TIME)
    {
        let is_same = |(name, print): (&String, &Print)| {
            let sculpted = name
                .strip_prefix(ASSETS)
                .and_then(|file| files.strokes(file));
            *print == (stamp(project, name), sculpted)
        };
        if !seen.is_old && !seen.files.iter().all(is_same) {
            seen.is_old = true;
            distance.done = None;
        }
        last = Some(*spot);
    }
    distance.next = last;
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
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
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
    fn add(&mut self, simple: &Simple, at: Affine3A, color: Option<Vec3>) {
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
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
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

/// All that making a cell takes, for another thread.
struct Maker {
    reader: Reader,
    drafts: Drafts,
    shared: Arc<Shared>,
    ring: u32,
    /// How far off it may be, in metres.
    error: f32,
    files: BTreeMap<String, Print>,
}

impl Maker {
    fn make(mut self) -> Made {
        let mut colored = Mold::default();
        let mut pictures = BTreeMap::new();
        // One that can't be read is told of by who has to show it.
        if let Ok((_, placed)) = self.reader.place() {
            self.fill(&placed, &mut colored, &mut pictures);
        }
        let mut meshes = Vec::new();
        if !colored.indices.is_empty() {
            meshes.push((None, colored.finish()));
        }
        let pictures = pictures.into_iter();
        meshes.extend(
            pictures.map(|(name, (still, mold)): (String, (Arc<Still>, Mold))| {
                (Some((name, still)), mold.finish())
            }),
        );
        Made {
            meshes,
            files: self.files,
        }
    }

    /// Notes that something is made from a file, and says which version it is.
    fn note(&mut self, name: &str) -> Stamp {
        let stamp = stamp(&self.reader.project, name);
        let sculpted = name.strip_prefix(ASSETS);
        let sculpted = sculpted.and_then(|file| Some(self.drafts.get(file)?.0));
        self.files.insert(name.into(), (stamp, sculpted));
        stamp
    }

    fn component<T: Reflect + TypePath>(&self, components: &Components) -> Option<T> {
        let kind = self.reader.kinds.find(T::short_type_path()).ok()?;
        let value = components.get(kind.name)?;
        let value = kind.read(&self.reader.registry.read(), value).ok()?;
        Some(*value.downcast().ok()?)
    }

    /// The mean colour of what a material is.
    fn mean(&mut self, look: &MaterialFile) -> Vec3 {
        let own = look.base_color.to_linear().to_vec3();
        let file = &look.pictures.color;
        if file.is_empty() {
            return own;
        }
        let name = material::name_of(file);
        let stamp = self.note(&name);
        let path = self.reader.project.join(&name);
        own * (self.shared.pictures).get(&name, stamp, || {
            let Ok(picture) = image::open(path) else {
                return Vec3::ONE;
            };
            let [r, g, b] = locus_cook::mean(&picture);
            Color::srgb_u8(r, g, b).to_linear().to_vec3()
        })
    }

    /// The colour that a `Material` gives in place of what is there.
    fn painted(&mut self, components: &Components) -> Option<Vec3> {
        let Material { file, .. } = self.component(components)?;
        if file.is_empty() {
            return None;
        }
        self.note(&material::name_of(&file));
        let look = material::read(&self.reader.registry.read(), &self.reader.project, &file);
        Some(self.mean(&look.unwrap_or_default()))
    }

    fn model(&mut self, path: &str) -> Option<(String, Arc<Still>)> {
        let (file, scene) = model::split(path)?;
        let name = model::name_of(path);
        let stamp = self.note(&name);
        let read = || {
            let (project, file) = (&self.reader.project, model::name_of(file));
            #[cfg(feature = "tools")]
            let still = match is_packed(project) {
                true => still::unpack(project, &file, scene),
                false => locus_cook::still(project, &file, scene),
            };
            #[cfg(not(feature = "tools"))]
            let still = still::unpack(project, &file, scene);
            Some(Arc::new(still.ok()??))
        };
        let still = self.shared.models.get(&name, stamp, read)?;
        Some((name, still))
    }

    fn fill(
        &mut self,
        placed: &BTreeMap<Id, Placed>,
        colored: &mut Mold,
        pictures: &mut BTreeMap<String, (Arc<Still>, Mold)>,
    ) {
        let mut below: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        for (id, Placed { record, .. }) in placed {
            if let Some(parent) = record.parent {
                below.entry(parent).or_default().push(*id);
            }
        }
        // The cell itself is where it is.
        let mut next: Vec<(Id, Affine3A)> = vec![(self.reader.known.id, Affine3A::IDENTITY)];
        while let Some((id, at)) = next.pop() {
            let components = &placed[&id].record.components;
            if components.get("Visibility") == Some(&"Hidden".into()) {
                continue;
            }
            for child in below.remove(&id).into_iter().flatten() {
                let place = self.component::<Transform>(&placed[&child].record.components);
                let place = place.unwrap_or_default().compute_affine();
                next.push((child, at * place));
            }
            if let Some(terrain) = self.component::<Terrain>(components) {
                let scattered = placed
                    .values()
                    .filter(|placed| placed.record.parent == Some(id));
                let scattered: Vec<&Components> =
                    scattered.map(|placed| &placed.record.components).collect();
                self.ground(terrain, at, &scattered, colored, pictures);
            }
            if components.contains_key("Scatter") {
                continue;
            }
            if let Some(Model(path)) = self.component(components)
                && let Some((name, still)) = self.model(&path)
            {
                let color = self.painted(components);
                self.stand(&name, &still, color, &[at], colored, pictures);
            }
            if let Some(shape) = self.component::<Shape>(components) {
                let color = self.painted(components).unwrap_or_else(|| {
                    let surface: Surface = self.component(components).unwrap_or_default();
                    surface.base_color.to_linear().to_vec3()
                });
                let simple = shape::simple(&shape);
                let size = simple
                    .places
                    .iter()
                    .map(|place| Vec3::from(*place).length());
                let size = 2.0 * size.fold(0.0, f32::max) * at.matrix3.x_axis.length();
                if size > self.error {
                    colored.add(&simple, at, Some(color));
                }
            }
        }
    }

    fn ground(
        &mut self,
        terrain: Terrain,
        at: Affine3A,
        scattered: &[&Components],
        colored: &mut Mold,
        pictures: &mut BTreeMap<String, (Arc<Still>, Mold)>,
    ) {
        for file in Afar::files(&terrain) {
            self.note(&material::name_of(&file));
        }
        for surface in &terrain.surfaces {
            if !surface.material.is_empty() {
                self.note(&material::name_of(&surface.material));
            }
        }
        let looks = Afar::looks(&terrain, &self.reader.registry.read(), &self.reader.project);
        let colors: Vec<Vec3> = looks.iter().map(|look| self.mean(look)).collect();
        let assets = self.reader.project.join(ASSETS);
        let Ok(ground) = Afar::read(terrain, &self.drafts, &assets) else {
            return;
        };
        ground.cover(&colors, at, self.ring, self.error, colored);
        for components in scattered {
            let Some(scatter) = self.component::<Scatter>(components) else {
                continue;
            };
            // Out of sight, as every cell is that is not there.
            if scatter.sight > 0.0 && scatter.sight < self.error / BLUR {
                continue;
            }
            let Some(Model(path)) = self.component(components) else {
                continue;
            };
            let Some((name, still)) = self.model(&path) else {
                continue;
            };
            let color = self.painted(components);
            let places = ground.places(&scatter).into_iter();
            let places: Vec<Affine3A> = places.map(|place| at * place.compute_affine()).collect();
            self.stand(&name, &still, color, &places, colored, pictures);
        }
    }

    /// Adds a model at some places.
    fn stand(
        &self,
        name: &str,
        still: &Arc<Still>,
        color: Option<Vec3>,
        places: &[Affine3A],
        colored: &mut Mold,
        pictures: &mut BTreeMap<String, (Arc<Still>, Mold)>,
    ) {
        /// Triangles that a small thing may have before its pictures are the better choice.
        const FEW: usize = 300;
        /// Errors across: what is larger has more pixels than its pictures.
        const LARGE: f32 = 180.0;
        // As `model::read` has it above all nodes.
        let turned = Affine3A::from_rotation_y(std::f32::consts::PI);
        let size = Vec3::from(still.low).distance(still.high.into());
        for at in places {
            let scale = at.matrix3.x_axis.length();
            let size = size * scale;
            if size < self.error {
                continue;
            }
            let fits = |level: &&Simple| level.error * scale <= self.error;
            let level = (still.levels.iter().rev().find(fits)).or(still.levels.first());
            let is_small = size < self.error * LARGE;
            let is_much = level.is_none_or(|level| level.indices.len() / 3 > FEW);
            if still.views.is_some() && (still.is_leafy || is_small && is_much) {
                let (_, mold) = (pictures.entry(name.into()))
                    .or_insert_with(|| (still.clone(), Mold::default()));
                mold.cross(still, *at * turned);
            } else if let Some(level) = level {
                colored.add(level, *at * turned, color);
            }
        }
    }
}
