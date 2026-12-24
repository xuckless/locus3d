//! Scatter: many copies of a model over the ground of a terrain. Where each stands follows from the seed and its place alone,
//! so it is the same in every run, and sculpting moves only those that stand where the ground changed. Copies are not
//! entities of the scene; how they are seen is in `patches`.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use avian3d::prelude::{Collider, RigidBody};
use bevy::camera::primitives::{Aabb, MeshAabb};
use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy_transform_interpolation::NoTransformEasing;
use rayon::prelude::*;

use super::patches::{Form, Patch};
use super::tiles::Name;
use super::{Ground, Land, Lands, Plot};
use crate::levels::{Far, Levels};
use crate::model::{self, Model, Part};
use crate::shape::{self, Solid};

/// Covers the ground of the Terrain that this entity is right below with copies of its `Model`, as trees, stones or grass.
/// With a `Solid` each copy is solid; one on a part of the model, such as a trunk, counts too. Leave its Transform as it is.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Model)]
pub struct Scatter {
    /// How many stand on 100 by 100 metres, where all may.
    pub density: f32,
    /// Another one puts them elsewhere.
    pub seed: u32,
    /// Between these heights above the Terrain's own place, in metres.
    pub height: Vec2,
    /// Where the ground is between so steep and so steep, in degrees: 0 is flat.
    pub slope: Vec2,
    /// Each has a size between these; 1 is the model's own.
    pub scale: Vec2,
    /// From 0, upright as trees, to 1, square to the ground as stones.
    pub lean: f32,
    /// Only where this one of the Terrain's surfaces is painted, counted from 0, and the denser the more there is of it.
    pub surface: Option<u32>,
    /// They are seen from no farther than this, in metres. With 0 from everywhere.
    pub sight: f32,
}

impl Default for Scatter {
    fn default() -> Self {
        Self {
            density: 20.0,
            seed: 0,
            height: vec2(0.0, 10_000.0),
            slope: vec2(0.0, 30.0),
            scale: vec2(0.8, 1.2),
            lean: 0.0,
            surface: None,
            sight: 0.0,
        }
    }
}

pub fn check_scatter(scatter: &mut Scatter) -> Result<(), String> {
    let Scatter {
        density,
        height,
        slope,
        scale,
        lean,
        sight,
        ..
    } = scatter;
    let rows = [
        (*density > 0.0, "density is above zero"),
        (
            height.x <= height.y,
            "height is from the lowest to the highest",
        ),
        (
            0.0 <= slope.x && slope.x <= slope.y && slope.y <= 90.0,
            "slope is from the least to the greatest, from 0 to 90 degrees",
        ),
        (
            0.0 < scale.x && scale.x <= scale.y,
            "scale is from the smallest to the largest, above zero",
        ),
        ((0.0..=1.0).contains(lean), "lean is from 0 to 1"),
        (*sight >= 0.0, "sight is not below zero"),
    ];
    match rows.into_iter().find(|(fits, _)| !fits) {
        Some((_, right)) => Err(right.into()),
        None => Ok(()),
    }
}

/// What one copy is made of, and where that is in the model.
pub struct Piece {
    pub at: Affine3A,
    pub what: What,
}

type Look = (Mesh3d, MeshMaterial3d<StandardMaterial>, Option<Levels>);

pub enum What {
    /// With a box around it.
    Seen(Look, Aabb),
    Felt(Collider),
}

/// The copies that stand, for the terrain and the land they were made for.
#[derive(Component)]
pub struct Sown {
    on: (Entity, Ground),
    pub pieces: Vec<Piece>,
    /// By their cell.
    pub copies: BTreeMap<u32, Copy>,
    /// Cells along X.
    pub across: u32,
    /// Of a ball around the model, from where a copy stands.
    pub radius: f32,
    pub patches: BTreeMap<[u32; 2], Patch>,
    pub form: Form,
    /// Where the eyes were, to a few metres, for which all is shown as it should be.
    pub done: Option<Vec<IVec3>>,
    /// All of them have been shown once.
    pub is_shown: bool,
}

pub struct Copy {
    pub at: Affine3A,
    /// Its bodies, in the order of the pieces.
    felt: Vec<Entity>,
}

/// On what the copies are made of: it is not of the model itself.
#[derive(Component)]
pub struct Copied;

pub fn plugin(app: &mut App) {
    app.add_observer(|scatter: On<Insert<Scatter>>, mut commands: Commands| {
        let entity = scatter.entity;
        commands.queue(move |world: &mut World| renew(world, entity));
    })
    .add_observer(|scatter: On<Remove<Scatter>>, mut commands: Commands| {
        commands
            .entity(scatter.entity)
            .queue_silenced(|entity: EntityWorldMut| {
                let id = entity.id();
                let world = entity.into_world_mut();
                renew(world, id);
                show_model(world, id, Visibility::Inherited);
                shape::harden_below(world, id);
            });
    });
}

/// The one that an entity is a part of the model of.
pub fn above(world: &World, entity: Entity) -> Option<Entity> {
    let up = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    std::iter::successors(Some(entity), up).find(|entity| world.get::<Scatter>(*entity).is_some())
}

/// Takes the copies away. `settle` makes them anew.
pub fn renew(world: &mut World, entity: Entity) {
    let sown = (world.get_entity_mut(entity).ok()).and_then(|mut entity| entity.take::<Sown>());
    let Some(mut sown) = sown else {
        return;
    };
    for body in sown.copies.into_values().flat_map(|copy| copy.felt) {
        world.despawn(body);
    }
    for patch in sown.patches.values_mut() {
        patch.clear(world);
    }
}

/// All below an entity but its copies, and where they are for it.
fn below(world: &World, entity: Entity) -> Vec<(Entity, Affine3A)> {
    let mut all = vec![(entity, Affine3A::IDENTITY)];
    let mut next = 0;
    while let Some((entity, place)) = all.get(next).copied() {
        next += 1;
        for child in world.get::<Children>(entity).into_iter().flatten() {
            if world.get::<Copied>(*child).is_none() {
                let local = world.get::<Transform>(*child).copied().unwrap_or_default();
                all.push((*child, place * local.compute_affine()));
            }
        }
    }
    all
}

/// Shows or hides the model itself, of which only the copies are to be seen.
fn show_model(world: &mut World, entity: Entity, visibility: Visibility) {
    for (part, _) in below(world, entity) {
        if world.get::<Part>(part).is_some() {
            world.entity_mut(part).insert(visibility);
        }
    }
}

fn pieces(world: &World, entity: Entity) -> Vec<Piece> {
    let meshes = world.resource::<Assets<Mesh>>();
    let mut pieces = Vec::new();
    for (part, at) in below(world, entity) {
        let look = model::first_mesh(world, part).zip(world.get(part));
        let is_part = world.get::<Part>(part).is_some() && world.get::<Far>(part).is_none();
        if let Some((mesh, material)) = look.filter(|_| is_part) {
            let (mesh, levels) = (Mesh3d(mesh.clone()), world.get(part).cloned());
            let look = (mesh, MeshMaterial3d::clone(material), levels);
            let own = meshes.get(model::first_mesh_of(&look.0, look.2.as_ref()));
            let around = own.and_then(|mesh| mesh.get_aabb()).unwrap_or_default();
            let what = What::Seen(look, around);
            pieces.push(Piece { at, what });
        }
        if world.get::<Solid>(part).is_some()
            && let Some(collider) = shape::form(world, part)
        {
            let what = What::Felt(collider);
            pieces.push(Piece { at, what });
        }
    }
    pieces
}

/// SplitMix64 by Sebastiano Vigna, which is in the public domain.
pub struct Chance(pub u64);

impl Chance {
    /// From 0 to below 1.
    pub fn roll(&mut self) -> f32 {
        (self.bits() >> 40) as f32 / (1_u64 << 24) as f32
    }

    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        bits ^ (bits >> 31)
    }
}

/// The ground cut into cells, in each of which one copy may stand.
struct Cells {
    side: f32,
    count: UVec2,
    size: Vec2,
}

impl Cells {
    fn new(scatter: &Scatter, size: Vec2) -> Self {
        let side = 100.0 / scatter.density.sqrt();
        let count = (size / side).ceil().as_uvec2();
        Self { side, count, size }
    }

    /// The copy of a cell, if one stands there.
    fn copy(&self, scatter: &Scatter, land: Plot, cell: u32) -> Option<Transform> {
        let at = uvec2(cell % self.count.x, cell / self.count.x);
        let mut chance = Chance(u64::from(scatter.seed) << 32 | u64::from(cell));
        if let Some(tile) = Name::of(&land.terrain.heights) {
            // Else all tiles would have theirs in the same places.
            let [x, z] = tile.at.to_array().map(|at| u64::from(at as u32));
            chance.0 ^= Chance(x << 32 | z).bits();
        }
        // The first says little about what it began with.
        chance.roll();
        let within = vec2(chance.roll(), chance.roll());
        let (turn, size) = (chance.roll(), chance.roll());
        let place = (at.as_vec2() + within) * self.side - self.size / 2.0;
        let (height, normal) = land.field.at(place)?;
        if let Some(surface) = scatter.surface
            && chance.roll() >= land.share(place, surface)
        {
            return None;
        }
        let slope = normal.y.min(1.0).acos().to_degrees();
        let fits = |range: Vec2, value: f32| range.x <= value && value <= range.y;
        if !fits(scatter.height, height) || !fits(scatter.slope, slope) {
            return None;
        }
        let lean = Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, normal), scatter.lean);
        Some(Transform {
            translation: vec3(place.x, height, place.y),
            rotation: lean * Quat::from_rotation_y(turn * std::f32::consts::TAU),
            scale: Vec3::splat(scatter.scale.x.lerp(scatter.scale.y, size)),
        })
    }

    /// Those that a piece of the ground touches.
    fn touched(&self, ground: Rect) -> impl Iterator<Item = u32> {
        let on = |at: f32, size: f32, count: u32| {
            (((at + size / 2.0) / self.side).max(0.0) as u32).min(count - 1)
        };
        let range = |from: f32, to: f32, size: f32, count: u32| -> RangeInclusive<u32> {
            on(from, size, count)..=on(to, size, count)
        };
        let x = range(ground.min.x, ground.max.x, self.size.x, self.count.x);
        let z = range(ground.min.y, ground.max.y, self.size.y, self.count.y);
        z.flat_map(move |z| x.clone().map(move |x| z * self.count.x + x))
    }
}

/// Makes the bodies of a copy.
fn spawn(world: &mut World, entity: Entity, pieces: &[Piece], at: Affine3A) -> Copy {
    let felt = pieces.iter().filter_map(|piece| {
        let What::Felt(collider) = &piece.what else {
            return None;
        };
        let place = Transform::from_matrix((at * piece.at).into());
        // As a `Part` it does not count for what the scene is made of. It never moves, so there is nothing to ease, which
        // would cost each of them time in every frame.
        let body = (Copied, Part, ChildOf(entity), place, Visibility::Inherited);
        let body = world.spawn((body, collider.clone(), RigidBody::Static, NoTransformEasing));
        Some(body.id())
    });
    Copy {
        felt: felt.collect(),
        at,
    }
}

/// How far the model reaches from where it stands.
fn radius(pieces: &[Piece]) -> f32 {
    let reach = pieces.iter().filter_map(|piece| {
        let What::Seen(_, around) = &piece.what else {
            return None;
        };
        let middle = piece.at.transform_point3a(around.center).length();
        let axes = [piece.at.x_axis, piece.at.y_axis, piece.at.z_axis];
        let scale = axes
            .map(|axis| axis.length())
            .into_iter()
            .fold(0.0, f32::max);
        Some(middle + around.half_extents.length() * scale)
    });
    reach.fold(0.0, f32::max)
}

impl Sown {
    /// A box around each mesh of each copy, and where that is as the `Scatter` sees it.
    pub fn boxes(&self) -> impl Iterator<Item = (&Aabb, Affine3A)> {
        self.copies.values().flat_map(|copy| {
            self.pieces.iter().filter_map(|piece| match &piece.what {
                What::Seen(_, around) => Some((around, copy.at * piece.at)),
                What::Felt(_) => None,
            })
        })
    }

    /// Works out anew what a patch has around it, or drops it if it has no copy.
    fn bound(&mut self, world: &mut World, key: [u32; 2]) {
        let copies = Patch::cells(key, self.across).filter_map(|cell| self.copies.get(&cell));
        let ends = copies.map(|copy| {
            let reach = Vec3::splat(self.radius * copy.at.matrix3.x_axis.length());
            let at = Vec3::from(copy.at.translation);
            (at - reach, at + reach)
        });
        let ends = ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        self.done = None;
        let Some((low, high)) = ends else {
            if let Some(mut patch) = self.patches.remove(&key) {
                patch.clear(world);
            }
            return;
        };
        let patch = self.patches.entry(key).or_default();
        (patch.low, patch.high, patch.is_old) = (low, high, true);
        // It would show how they stood.
        patch.coming = None;
    }
}

/// Makes the copies that are missing.
pub fn settle(world: &mut World) {
    let mut scatters = world.query::<(Entity, &Scatter, Option<&ChildOf>, Option<&Sown>)>();
    let grounds = scatters.iter(world).map(|(entity, _, of, sown)| {
        let on = of.and_then(|of| Some((of.parent(), *world.get::<Ground>(of.parent())?)));
        (entity, on, sown.map(|sown| sown.on))
    });
    let stale: Vec<_> = grounds.filter(|(_, on, sown)| on != sown).collect();
    for (entity, on, _) in stale {
        renew(world, entity);
        if let Some(on) = on {
            if model::is_loading(world, entity) {
                continue;
            }
            sow(world, entity, on);
        }
        world.resource_mut::<model::Looks>().given += 1;
    }
}

/// More take minutes to make and more memory than there is.
const MOST: u32 = 400_000;

/// Where the copies stand on a terrain.
pub(super) fn places(scatter: &Scatter, plot: Plot) -> Vec<Transform> {
    let cells = Cells::new(scatter, plot.field.size);
    let count = u64::from(cells.count.x) * u64::from(cells.count.y);
    if count > u64::from(MOST) || scatter.surface.is_some_and(|surface| !plot.has(surface)) {
        return Vec::new();
    }
    let all = (0..count as u32).into_par_iter();
    all.filter_map(|cell| cells.copy(scatter, plot, cell))
        .collect()
}

fn sow(world: &mut World, entity: Entity, on: (Entity, Ground)) {
    let scatter = world.get::<Scatter>(entity).expect("asked for").clone();
    let pieces = pieces(world, entity);
    let radius = radius(&pieces);
    show_model(world, entity, Visibility::Hidden);
    world.resource_scope(|world, lands: Mut<Lands>| {
        let land = lands.get(&on.1).expect("those in use are kept");
        let cells = Cells::new(&scatter, land.field.size);
        let count = u64::from(cells.count.x) * u64::from(cells.count.y);
        let mut sown = Sown {
            on,
            pieces,
            copies: default(),
            across: cells.count.x,
            radius,
            patches: default(),
            form: default(),
            done: None,
            is_shown: false,
        };
        if let Some(surface) = scatter.surface.filter(|surface| !land.plot().has(*surface)) {
            error!("nothing of a Scatter is shown: its Terrain has no surface {surface}; the first is 0");
        }
        if count > u64::from(MOST) {
            error!("a Scatter of density {} would try {count} places on this terrain, and {MOST} are the most: nothing of it is shown", scatter.density);
        } else {
            let places: Vec<(u32, Transform)> = (0..count as u32)
                .into_par_iter()
                .filter_map(|cell| Some((cell, cells.copy(&scatter, land.plot(), cell)?)))
                .collect();
            for (cell, copy) in places {
                let copy = spawn(world, entity, &sown.pieces, copy.compute_affine());
                sown.copies.insert(cell, copy);
            }
            let keys = (sown.copies.keys()).map(|cell| Patch::key(*cell, sown.across));
            for key in keys.collect::<BTreeSet<_>>() {
                sown.bound(world, key);
            }
        }
        world.entity_mut(entity).insert(sown);
    });
}

/// What was done to the ground.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    Raised,
    Painted,
}

/// Moves, adds and takes away copies on ground that changed.
pub fn follow(world: &mut World, terrain: Entity, land: &Land, changed: &[Rect], why: Why) {
    let mut scatters = world.query::<(Entity, &Scatter, &Sown)>();
    let on_it: Vec<(Entity, Scatter)> = (scatters.iter(world))
        .filter(|(_, scatter, sown)| {
            sown.on.0 == terrain && (why == Why::Raised || scatter.surface.is_some())
        })
        .map(|(entity, scatter, _)| (entity, scatter.clone()))
        .collect();
    for (entity, scatter) in on_it {
        let mut sown = (world.entity_mut(entity).take::<Sown>()).expect("just seen");
        let cells = Cells::new(&scatter, land.field.size);
        let mut touched: Vec<u32> = (changed.iter())
            .flat_map(|ground| cells.touched(*ground))
            .collect();
        touched.sort_unstable();
        touched.dedup();
        let mut moved = BTreeSet::new();
        for cell in touched {
            let copy = cells.copy(&scatter, land.plot(), cell);
            match (sown.copies.get_mut(&cell), copy) {
                (Some(old), Some(copy)) => {
                    old.at = copy.compute_affine();
                    let pieces = sown.pieces.iter();
                    let felt = pieces.filter(|piece| matches!(piece.what, What::Felt(_)));
                    for (piece, body) in felt.zip(&old.felt) {
                        let place = Transform::from_matrix((old.at * piece.at).into());
                        world.entity_mut(*body).insert(place);
                    }
                }
                (None, Some(copy)) => {
                    let new = spawn(world, entity, &sown.pieces, copy.compute_affine());
                    sown.copies.insert(cell, new);
                }
                (Some(_), None) => {
                    for body in (sown.copies.remove(&cell))
                        .into_iter()
                        .flat_map(|copy| copy.felt)
                    {
                        world.despawn(body);
                    }
                }
                (None, None) => continue,
            }
            moved.insert(Patch::key(cell, sown.across));
        }
        for key in moved {
            sown.bound(world, key);
        }
        world.entity_mut(entity).insert(sown);
    }
}
