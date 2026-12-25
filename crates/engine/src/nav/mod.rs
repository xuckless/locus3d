//! Navmeshes: where walkers of one size can go. They are made in the background from what is solid and never moves, tile by
//! tile, and anew where that changed. The baker and the searches are navmesh-rs, a port of Recast and Detour: it keeps to one
//! order in all it does, which landmass does not, and playtests are to repeat to the tick.
//!
//! In a game nothing may depend on how soon a job is done: the first tick waits for all of them, and what changed in a tick
//! counts `DELAY` ticks later, for which that tick waits if it has to.

mod ground;
mod picture;
pub mod walk;

pub use picture::Lines;

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::{Collider, ColliderOf, PhysicsSystems, RigidBody};
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use locus_protocol::{CommandError, Id, Mode, Navmesh as Listed, NavmeshLink, Path, PathPoint};
use navmesh_rs::bake::{
    BakeConfig, BakeError, BakeJob, BakeManifest, GridLayout, JobOptions, TileInstaller, TileKey,
    TileOutput,
};
use navmesh_rs::detour::{
    MeshTile, NavMesh, NavMeshQuery, POLYTYPE_GROUND, POLYTYPE_OFFMESH_CONNECTION, Poly, PolyRef,
    QueryFilter, RAYCAST_USE_COSTS, STRAIGHTPATH_OFFMESH_CONNECTION, Status, StraightPathPoint,
};
use navmesh_rs::{Budget, Error, Workspace};

use crate::ids::SceneId;
use crate::mode::Game;
use crate::origin::{self, Origin};
use ground::{Area, Bounds, Link, Piece, Source, rectangle, seen_from};

/// Ticks from a change in a running game until it counts.
const DELAY: u64 = 6;
/// Squares of a tile to a side.
const TILE: i32 = 48;
const MOST_TILES: f32 = 16384.0;
/// As far as heights are told apart: half of a square.
const FINE: f32 = 0.5;
/// The baker's number for ground without an area. Those with one count from 1 to `MOST_COSTS`.
const PLAIN: u8 = 0;
const MOST_COSTS: usize = 62;
/// The flag of all that can be walked on.
const OPEN: u16 = 1;
/// The most that a search looks at. Of polygons, which are large where nothing is in the way.
const NODES: usize = 8192;
/// The most polygons of a way.
const LONGEST: usize = 2048;

/// Where walkers of one size can go, in a box around this entity: on all that is `Solid` and Static. It is made in the
/// background, and anew where that changes. For walkers of other sizes add more of them. `path` asks it for a way.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub struct Navmesh {
    /// Of the box, in metres along the axes of the world.
    pub size: Vec3,
    /// Of the walker, in metres. The next four are best as in its `Character` and `Solid`.
    pub radius: f32,
    pub height: f32,
    pub step_height: f32,
    /// In degrees.
    pub steepest_slope: f32,
    /// How fine it is: the side of the squares that it is worked out on, in metres. Half the radius is good. For a wide land
    /// take more, which is quicker to make.
    pub cell: f32,
}

impl Default for Navmesh {
    fn default() -> Self {
        Self {
            size: vec3(64.0, 20.0, 64.0),
            radius: 0.4,
            height: 1.8,
            step_height: 0.35,
            steepest_slope: 45.0,
            cell: 0.2,
        }
    }
}

/// A box, turned about Y at most, whose ground costs more to walk on, as mud or a road does, or is closed. Where several lie
/// over each other, the dearest counts.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub struct NavArea {
    pub size: Vec3,
    /// A metre here counts as so many. 1 is as everywhere else, and the least.
    pub cost: f32,
    /// Nobody walks here.
    pub closed: bool,
}

impl Default for NavArea {
    fn default() -> Self {
        Self {
            size: vec3(4.0, 2.0, 4.0),
            cost: 5.0,
            closed: false,
        }
    }
}

/// How a `Navigator` gets over a `NavLink`.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Crossing {
    /// Straight ahead, off a ledge too.
    #[default]
    Walk,
    /// In one jump, as high as its `Character` can.
    Jump,
    /// It waits until nothing solid is in the way. As it comes the link emits "knocked", with the id of who waits.
    Door,
}

/// A way from here to another place that no ground makes: over a gap, down a ledge, through a door that is Static.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub struct NavLink {
    /// The other end, as seen from this entity. Both ends are on the ground.
    pub to: Vec3,
    pub both_ways: bool,
    pub by: Crossing,
    /// So far from an end the ground may be, in metres.
    pub width: f32,
    /// A metre of it counts as so many; at least 1.
    pub cost: f32,
    /// Whether it can be used now.
    pub open: bool,
}

impl Default for NavLink {
    fn default() -> Self {
        Self {
            to: vec3(0.0, 0.0, -3.0),
            both_ways: true,
            by: Crossing::Walk,
            width: 0.5,
            cost: 1.0,
            open: true,
        }
    }
}

pub fn check_navmesh(navmesh: &mut Navmesh) -> Result<(), String> {
    let Navmesh {
        size,
        radius,
        height,
        step_height,
        steepest_slope,
        cell,
    } = *navmesh;
    let tiles = (size.xz() / (cell * TILE as f32)).ceil().element_product();
    let rows = [
        (
            size.min_element() > 0.0 && cell > 0.0 && height > 0.0,
            "size, height and cell are above zero".into(),
        ),
        (
            radius >= 0.0 && step_height >= 0.0,
            "radius and step_height are not below zero".into(),
        ),
        (
            (0.0..90.0).contains(&steepest_slope),
            "steepest_slope is from 0 up to, not including, 90 degrees".into(),
        ),
        (
            tiles <= MOST_TILES,
            format!(
                "it would have {tiles} tiles, and {MOST_TILES} are the most: take a larger cell or a smaller size"
            ),
        ),
        (
            size.y / (cell * FINE) <= 8000.0,
            "it is too high for so small a cell: at most 4000 cells".into(),
        ),
    ];
    match rows.into_iter().find(|(fits, _)| !fits) {
        Some((_, right)) => Err(right),
        None => Ok(()),
    }
}

pub fn check_area(area: &mut NavArea) -> Result<(), String> {
    (area.size.min_element() > 0.0 && area.cost >= 1.0)
        .then_some(())
        .ok_or("size is above zero, and cost at least 1; closed keeps walkers out".into())
}

pub fn check_link(link: &mut NavLink) -> Result<(), String> {
    (link.width > 0.0 && link.cost >= 1.0 && link.to != Vec3::ZERO)
        .then_some(())
        .ok_or("width is above zero, cost at least 1, and to another place than its own".into())
}

/// What a navmesh is made by; another one makes all of it anew.
#[derive(Clone, PartialEq)]
struct Plan {
    navmesh: Navmesh,
    /// In the world. All places in it count from there.
    middle: DVec3,
}

impl Plan {
    fn bounds(&self) -> Bounds {
        Bounds {
            min: -self.navmesh.size / 2.0,
            max: self.navmesh.size / 2.0,
        }
    }

    fn config(&self) -> BakeConfig {
        let Navmesh {
            radius,
            height,
            step_height,
            steepest_slope,
            cell,
            ..
        } = self.navmesh;
        let fine = cell * FINE;
        let up = |size: f32, unit: f32| (size / unit).ceil() as i32;
        let square_metres = |count: f32| (count / (cell * cell)).ceil() as i32;
        let mut config = BakeConfig::default();
        let recast = &mut config.recast;
        recast.tile_size = TILE;
        recast.cs = cell;
        recast.ch = fine;
        recast.walkable_slope_angle = steepest_slope;
        // Three squares are the least that Recast takes.
        recast.walkable_height = up(height, fine).max(3);
        recast.walkable_climb = up(step_height, fine);
        recast.walkable_radius = up(radius, cell);
        recast.max_edge_len = up(12.0, cell);
        // Less is a table or the top of a wall.
        recast.min_region_area = square_metres(1.0);
        recast.merge_region_area = square_metres(16.0);
        recast.detail_sample_dist = cell * 6.0;
        recast.detail_sample_max_error = fine;
        config.walkable_height = height;
        config.walkable_radius = radius;
        config.walkable_climb = step_height.max(fine);
        // Recast's filter of ledges also refuses ground whose neighbors are more than one climb from each other, as the steps
        // before and behind one are: stairs would need twice the step_height. No way leads down a ledge without it either,
        // as squares join only within the climb, and the radius keeps walkers off the edge.
        config.filter_ledge = false;
        config
    }

    fn grid(&self) -> Result<GridLayout, Error> {
        let Bounds { min, max } = self.bounds();
        let tile = self.navmesh.cell * TILE as f32;
        let tiles = ((max - min) / tile).ceil().as_ivec3();
        GridLayout::new(min.into(), max.y, tiles.x, tiles.z, &self.config())
    }
}

/// What a job gives back.
type Baked = Result<(Vec<TileOutput>, BakeManifest), BakeError>;

/// One tile after the other, as many at once as there are cores.
fn bake(
    source: &Source,
    config: &BakeConfig,
    keys: Vec<TileKey>,
    mut manifest: BakeManifest,
) -> Baked {
    let grid = manifest.grid;
    let mut job = BakeJob::new(source, config, &grid, keys, JobOptions::default())?;
    job.skip_unchanged(&manifest, &mut Workspace::new())?;
    job.run_parallel()?;
    let tiles = std::iter::from_fn(|| job.next_ready()).collect();
    manifest.apply(&job.manifest_delta())?;
    Ok((tiles, manifest))
}

struct Job {
    /// The tick at whose end it counts, if a game runs.
    due: u64,
    task: Task<Baked>,
}

/// One navmesh and what is still to be done for it.
pub struct Made {
    plan: Plan,
    config: BakeConfig,
    pub nav: NavMesh,
    manifest: BakeManifest,
    areas: Vec<Area>,
    links: Vec<Link>,
    dirty: BTreeSet<TileKey>,
    job: Option<Job>,
    /// Of each tile, how often it was made anew: for its picture.
    pub versions: BTreeMap<TileKey, u32>,
    /// How often any of it was made anew. What polygons are named holds for one version.
    version: u64,
    error: Option<String>,
}

impl Made {
    fn new(plan: Plan, number: u64) -> Result<Self, Error> {
        let config = plan.config();
        let grid = plan.grid()?;
        Ok(Self {
            nav: empty(&grid)?,
            manifest: BakeManifest::new(&config, &grid)?,
            config,
            plan,
            areas: Vec::new(),
            links: Vec::new(),
            dirty: grid.keys().into_iter().collect(),
            job: None,
            versions: BTreeMap::new(),
            version: number << 32,
            error: None,
        })
    }

    /// The tiles that need to know what is in a box.
    fn touch(&mut self, bounds: Bounds) {
        let grid = &self.manifest.grid;
        let on = |at: Vec3| (at - Vec3::from(grid.origin)) / grid.tile_extent;
        let room = Vec3::splat(grid.halo);
        let from = on(bounds.min - room).floor().max(Vec3::ZERO).as_ivec3();
        let last = IVec3::new(grid.tiles_x - 1, 0, grid.tiles_z - 1);
        let to = on(bounds.max + room).floor().min(last.as_vec3()).as_ivec3();
        for z in from.z..=to.z {
            self.dirty.extend((from.x..=to.x).map(|x| TileKey { x, z }));
        }
    }

    /// Takes over the areas and links as they are now.
    fn lay(&mut self, areas: Vec<Area>, links: Vec<Link>) {
        let old = std::mem::replace(&mut self.areas, areas.clone());
        for area in different(&old, &areas) {
            self.touch(area.bounds());
        }
        let old = std::mem::replace(&mut self.links, links.clone());
        for link in different(&old, &links) {
            for end in [link.from, link.to] {
                self.touch(Bounds { min: end, max: end });
            }
        }
    }

    fn begin(&mut self, pieces: &[&Piece], due: u64) {
        let bounds = self.plan.bounds();
        let source = Source {
            pieces: (pieces.iter())
                .map(|piece| piece.seen_from(self.plan.middle))
                .collect(),
            areas: self.areas.clone(),
            links: self.links.clone(),
            bounds,
            layer: self.plan.navmesh.height * 0.8,
        };
        let keys = std::mem::take(&mut self.dirty).into_iter().collect();
        let (config, manifest) = (self.config, self.manifest.clone());
        let task = AsyncComputeTaskPool::get()
            .spawn(async move { bake(&source, &config, keys, manifest) });
        self.job = Some(Job { due, task });
    }

    fn apply(&mut self, baked: Baked) {
        self.version += 1;
        let take = || -> Result<(), BakeError> {
            let (tiles, manifest) = baked?;
            self.manifest = manifest;
            let mut installer = TileInstaller::new();
            for tile in tiles {
                *self.versions.entry(tile.key).or_default() += 1;
                installer.push(tile);
            }
            installer.install(&mut self.nav, &mut Budget::unlimited())?;
            Ok(())
        };
        self.error = take().err().map(|error| error.to_string());
    }

    /// The same tiles put together in one order. Else the way that a search takes among equal ones would depend on what was
    /// changed before the game began.
    fn put_together(&mut self) -> Result<(), Error> {
        self.version += 1;
        let mut new = empty(&self.manifest.grid)?;
        for key in self.manifest.grid.keys() {
            if let Some(tile) = self.tile(key) {
                new.add_tile(tile.data.clone())?;
            }
        }
        self.nav = new;
        Ok(())
    }

    fn tile(&self, key: TileKey) -> Option<&MeshTile> {
        self.nav.tile(self.nav.tile_index_at(key.x, key.z, 0)?)
    }
}

/// Those that only one of the two has.
fn different<'a, T: PartialEq>(old: &'a [T], new: &'a [T]) -> Vec<&'a T> {
    let only = |these: &'a [T], those: &'a [T]| these.iter().filter(|one| !those.contains(one));
    match old == new {
        true => Vec::new(),
        false => only(old, new).chain(only(new, old)).collect(),
    }
}

fn empty(grid: &GridLayout) -> Result<NavMesh, Error> {
    const POLYGONS: i32 = 1 << 14;
    let mut nav = NavMesh::new(&grid.nav_mesh_params(grid.tiles_x * grid.tiles_z, POLYGONS))?;
    // Jumps go farther than to the next tile.
    nav.set_global_off_mesh_links(true);
    Ok(nav)
}

/// What a walker pays, and which links it can use: asked for in each search, so that a door opens without baking.
#[derive(Clone, Default)]
pub struct Rules {
    /// By the baker's numbers, from 1 on.
    costs: Vec<f32>,
    /// By the baker's numbers.
    links: Vec<LinkRule>,
    /// How often they changed.
    version: u64,
}

#[derive(Clone, Copy, PartialEq)]
struct LinkRule {
    id: Id,
    cost: f32,
    open: bool,
    by: Crossing,
}

/// The rules for one navmesh.
pub struct Allowed<'a>(&'a Rules, &'a NavMesh);

impl Rules {
    /// The number of what costs this much.
    fn number(&mut self, cost: f32) -> u8 {
        let known = self.costs.iter().position(|known| *known == cost);
        let at = known.unwrap_or_else(|| {
            self.costs.push(cost);
            self.version += 1;
            self.costs.len() - 1
        });
        // There are no more numbers. The last one is then as dear as the first that did not fit.
        (at + 1).min(MOST_COSTS) as u8
    }

    fn cost(&self, number: u8) -> f32 {
        match number {
            PLAIN => 1.0,
            number => self.costs[usize::from(number) - 1],
        }
    }
}

impl Allowed<'_> {
    fn link(&self, polygon: PolyRef, tile: &MeshTile) -> LinkRule {
        let at = self.1.decode_poly_id_poly(polygon) - tile.header.off_mesh_base as u32;
        self.0.links[tile.off_mesh_cons[at as usize].user_id as usize]
    }
}

impl QueryFilter for Allowed<'_> {
    fn pass_filter(&self, polygon: PolyRef, tile: &MeshTile, poly: &Poly) -> bool {
        poly.poly_type() != POLYTYPE_OFFMESH_CONNECTION || self.link(polygon, tile).open
    }

    fn cost(
        &self,
        from: &[f32; 3],
        to: &[f32; 3],
        _: Option<(PolyRef, &MeshTile, &Poly)>,
        (polygon, tile, poly): (PolyRef, &MeshTile, &Poly),
        _: Option<(PolyRef, &MeshTile, &Poly)>,
    ) -> f32 {
        let cost = match poly.poly_type() {
            POLYTYPE_OFFMESH_CONNECTION => self.link(polygon, tile).cost,
            _ => self.0.cost(poly.area()),
        };
        Vec3::from(*from).distance((*to).into()) * cost
    }
}

/// All navmeshes of the scene, and what they were made from.
#[derive(Resource, Default)]
pub struct Navmeshes {
    pub all: BTreeMap<Id, Made>,
    pub rules: Rules,
    /// None while there is no navmesh.
    pieces: Option<BTreeMap<Entity, Piece>>,
    /// Those that may be solid otherwise than it says there.
    stale: BTreeSet<Entity>,
    /// Whether they were put together for the game that runs.
    is_of_game: bool,
    /// How many there have been, so that one that comes back is told from the last.
    count: u64,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Navmeshes>()
        .add_plugins((picture::plugin, walk::plugin))
        .add_observer(|gone: On<Remove<Collider>>, mut all: ResMut<Navmeshes>| {
            if all.pieces.is_some() {
                all.stale.insert(gone.entity);
            }
        })
        .add_observer(
            |body: On<Insert<RigidBody>>,
             below: Query<&avian3d::prelude::RigidBodyColliders>,
             mut all: ResMut<Navmeshes>| {
                if all.pieces.is_some() {
                    let below = below.get(body.entity).into_iter().flatten();
                    all.stale.extend(below);
                }
            },
        )
        .add_systems(Update, |world: &mut World| {
            if world.resource::<Game>().mode() == Mode::Edit {
                settle(world);
            }
        })
        // By then Avian knows where all is, also what a command moved just before the tick.
        .add_systems(FixedPostUpdate, tick.after(PhysicsSystems::Last));
}

type Moved = Or<(
    Changed<GlobalTransform>,
    Changed<Collider>,
    Changed<ColliderOf>,
)>;

fn moved(colliders: Query<Entity, (With<Collider>, Moved)>) -> Vec<Entity> {
    colliders.iter().collect()
}

/// Finds out what changed since the last time, and which tiles that touches.
fn notice(world: &mut World) {
    let mut plans = world.query::<(&SceneId, &Navmesh, Entity)>();
    let plans: BTreeMap<Id, Plan> = (plans.iter(world))
        .map(|(id, navmesh, entity)| {
            let navmesh = navmesh.clone();
            let middle = origin::true_place(world, entity).translation;
            (id.0, Plan { navmesh, middle })
        })
        .collect();
    if plans.is_empty() {
        let mut all = world.resource_mut::<Navmeshes>();
        if all.pieces.is_some() {
            *all = default();
        }
        return;
    }
    let mut stale = world.run_system_cached(moved).expect("it always runs");
    world.resource_scope(|world, mut all: Mut<Navmeshes>| {
        let all = &mut *all;
        if all.pieces.is_none() {
            let mut colliders = world.query_filtered::<Entity, With<Collider>>();
            stale = colliders.iter(world).collect();
        }
        let pieces = all.pieces.get_or_insert_default();
        all.stale.extend(stale);
        let mut touched = Vec::new();
        for entity in std::mem::take(&mut all.stale) {
            let new = Piece::of(world, entity);
            if new.as_ref() != pieces.get(&entity) {
                let old = pieces.remove(&entity);
                touched.extend(old.into_iter().chain(new.clone()));
                if let Some(new) = new {
                    pieces.insert(entity, new);
                }
            }
        }
        all.all.retain(|id, _| plans.contains_key(id));
        for (id, plan) in plans {
            let middle = plan.middle;
            if !(all.all.get(&id)).is_some_and(|made| made.plan == plan) {
                all.count += 1;
                match Made::new(plan, all.count) {
                    Ok(made) => all.all.insert(id, made),
                    // `check_navmesh` lets none in for which that could be, but for places without a number.
                    Err(error) => {
                        error!("the navmesh {} can't be made: {error}", id.0);
                        all.all.remove(&id);
                        continue;
                    }
                };
            }
            let made = all.all.get_mut(&id).expect("just made");
            for piece in &touched {
                made.touch(piece.seen_from(middle).bounds);
            }
            let areas = areas(world, &mut all.rules, middle);
            let links = links(world, &mut all.rules, middle);
            made.lay(areas, links);
        }
    });
}

fn areas(world: &mut World, rules: &mut Rules, middle: DVec3) -> Vec<Area> {
    let mut areas = world.query::<(&SceneId, &NavArea, Entity)>();
    let mut areas: Vec<_> = areas.iter(world).collect();
    // The last counts.
    let order = |area: &NavArea| {
        if area.closed {
            f32::INFINITY
        } else {
            area.cost
        }
    };
    areas.sort_unstable_by(|(id, a, _), (other, b, _)| {
        order(a).total_cmp(&order(b)).then(id.0.cmp(&other.0))
    });
    let row = |(id, area, entity): (&SceneId, &NavArea, Entity)| {
        let place = seen_from(world, entity, middle);
        let half = area.size / 2.0;
        let corners = rectangle(-half, half).map(|corner| place.transform_point3(corner));
        let high = place.transform_point3(half.with_x(0.0).with_z(0.0)).y;
        let low = place.transform_point3((-half).with_x(0.0).with_z(0.0)).y;
        Area {
            id: id.0,
            corners,
            bottom: low.min(high),
            top: low.max(high),
            number: match area.closed {
                true => 0,
                false => rules.number(area.cost),
            },
        }
    };
    areas.into_iter().map(row).collect()
}

fn links(world: &mut World, rules: &mut Rules, middle: DVec3) -> Vec<Link> {
    let mut links = world.query::<(&SceneId, &NavLink, Entity)>();
    let mut links: Vec<_> = links.iter(world).collect();
    links.sort_unstable_by_key(|(id, ..)| id.0);
    let row = |(id, link, entity): (&SceneId, &NavLink, Entity)| {
        let place = seen_from(world, entity, middle);
        let now = LinkRule {
            id: id.0,
            cost: link.cost,
            open: link.open,
            by: link.by,
        };
        let known = rules.links.iter().position(|known| known.id == id.0);
        let number = known.unwrap_or_else(|| {
            rules.links.push(now);
            rules.links.len() - 1
        });
        if rules.links[number] != now {
            rules.links[number] = now;
            rules.version += 1;
        }
        Link {
            number: number as u32,
            from: place.translation.into(),
            to: place.transform_point3(link.to),
            radius: link.width,
            both_ways: link.both_ways,
        }
    };
    links.into_iter().map(row).collect()
}

/// In an order that is the same in every run.
fn sorted(pieces: &Option<BTreeMap<Entity, Piece>>) -> Vec<&Piece> {
    let mut pieces: Vec<&Piece> = pieces.iter().flat_map(BTreeMap::values).collect();
    pieces.sort_by_cached_key(|piece| piece.order());
    pieces
}

/// Takes what is done and begins what is to do. Whether nothing is left. Once a game's ticks run they see to it.
pub fn settle(world: &mut World) -> bool {
    let game = world.resource::<Game>();
    let mode = game.mode();
    if game.tick() > 0 {
        return true;
    }
    notice(world);
    let mut all = world.resource_mut::<Navmeshes>();
    let Navmeshes {
        all,
        pieces,
        is_of_game,
        ..
    } = &mut *all;
    let mut is_all = true;
    let mut ground = None;
    for made in all.values_mut() {
        if let Some(mut job) = made.job.take() {
            match block_on(poll_once(&mut job.task)) {
                Some(baked) => made.apply(baked),
                None => made.job = Some(job),
            }
        }
        if made.job.is_none() && !made.dirty.is_empty() {
            made.begin(ground.get_or_insert_with(|| sorted(pieces)), 0);
        }
        is_all &= made.job.is_none();
    }
    if mode != Mode::Edit && is_all && !*is_of_game {
        for made in all.values_mut() {
            if let Err(error) = made.put_together() {
                made.error = Some(error.to_string());
            }
        }
        *is_of_game = true;
    }
    is_all
}

fn tick(world: &mut World) {
    notice(world);
    let now = world.resource::<Game>().tick();
    let mut all = world.resource_mut::<Navmeshes>();
    let Navmeshes { all, pieces, .. } = &mut *all;
    let mut ground = None;
    for made in all.values_mut() {
        if let Some(job) = made.job.take_if(|job| job.due <= now) {
            made.apply(block_on(job.task));
        }
        if made.job.is_none() && !made.dirty.is_empty() {
            made.begin(ground.get_or_insert_with(|| sorted(pieces)), now + DELAY);
        }
    }
}

impl Made {
    /// Where its middle is as the engine counts now: what is to be added to its places.
    pub fn offset(&self, zero: &Origin) -> Vec3 {
        (self.plan.middle - zero.0.as_dvec3()).as_vec3()
    }
}

impl Navmeshes {
    /// Whether some ground is being made anew.
    fn is_going_on(&self) -> bool {
        (self.all.values()).any(|made| made.job.is_some() || !made.dirty.is_empty())
    }

    /// The ground of a navmesh next to a place, both counted from its middle.
    fn near(&self, made: &Made, at: Vec3) -> Option<(PolyRef, Vec3)> {
        let Navmesh { radius, height, .. } = made.plan.navmesh;
        let reach = vec3(radius + 0.5, height, radius + 0.5);
        let query = NavMeshQuery::new(&made.nav, 1).ok()?;
        let allowed = Allowed(&self.rules, &made.nav);
        let (polygon, point, _) =
            (query.find_nearest_poly(&at.into(), &reach.into(), &allowed)).ok()?;
        (polygon != 0).then_some((polygon, point.into()))
    }
}

impl Navmeshes {
    /// The ends of a link that no ground is at; None if it is elsewhere.
    fn missing(&self, made: &Made, link: &Link) -> Option<Vec<&'static str>> {
        let bounds = made.plan.bounds();
        let within = |at: Vec3| at.cmpge(bounds.min).all() && at.cmple(bounds.max).all();
        if !within(link.from) && !within(link.to) {
            return None;
        }
        let is_missing = |(_, at): &(&str, Vec3)| {
            let ground = self.near(made, *at).map(|(_, ground)| ground);
            !ground.is_some_and(|ground| {
                ground.xz().distance(at.xz()) <= link.radius
                    && (ground.y - at.y).abs() <= made.config.walkable_climb
            })
        };
        let ends = [("its own place", link.from), ("to", link.to)];
        Some(
            ends.into_iter()
                .filter(is_missing)
                .map(|(end, _)| end)
                .collect(),
        )
    }

    /// Whether some navmesh has ground at both ends of an entity's link.
    fn is_joined(&self, id: Id) -> bool {
        self.all.values().any(|made| {
            let of = |link: &&Link| self.rules.links[link.number as usize].id == id;
            let link = made.links.iter().find(of);
            link.and_then(|link| self.missing(made, link))
                .is_some_and(|ends| ends.is_empty())
        })
    }
}

/// For a game that begins.
pub fn begin(world: &mut World) {
    world.resource_mut::<Navmeshes>().is_of_game = false;
    walk::begin(world);
}

/// The `Navmeshes` command.
pub fn list(world: &World) -> Vec<Listed> {
    let all = world.resource::<Navmeshes>();
    let row = |(id, made): (&Id, &Made)| {
        let tiles = made.versions.keys().filter_map(|key| made.tile(*key));
        let mut listed = Listed {
            id: *id,
            polygons: 0,
            area: 0.0,
            links: Vec::new(),
            error: made.error.clone(),
        };
        for tile in tiles {
            let ground = tile
                .polys
                .iter()
                .filter(|poly| poly.poly_type() == POLYTYPE_GROUND);
            for poly in ground {
                let corners = corners(tile, poly);
                let sides = corners.iter().zip(corners.iter().cycle().skip(1));
                let turned = sides.map(|(a, b)| a.z * b.x - a.x * b.z).sum::<f32>();
                listed.polygons += 1;
                listed.area += turned.abs() / 2.0;
            }
        }
        for link in &made.links {
            let Some(missing) = all.missing(made, link) else {
                continue;
            };
            listed.links.push(NavmeshLink {
                id: all.rules.links[link.number as usize].id,
                error: (!missing.is_empty()).then(|| {
                    let radius = link.radius;
                    let ends = missing.join(" and ");
                    format!("there is no ground of this navmesh within {radius} m of {ends}")
                }),
            });
        }
        listed
    };
    all.all.iter().map(row).collect()
}

/// Of a polygon, in turn.
fn corners(tile: &MeshTile, poly: &Poly) -> Vec<Vec3> {
    let corner = |at: &u16| Vec3::from_slice(&tile.verts[usize::from(*at) * 3..]);
    poly.verts[..usize::from(poly.vert_count)]
        .iter()
        .map(corner)
        .collect()
}

/// Takes out corners that are only there as the search goes from polygon to polygon: those beside which one sees the next
/// and gets there no dearer.
fn shorten(
    query: &NavMeshQuery,
    allowed: &Allowed,
    start: PolyRef,
    points: &mut Vec<StraightPathPoint>,
) {
    let cost = |polygon: PolyRef, from: [f32; 3], to: [f32; 3]| {
        let ray = query.raycast_with(polygon, &from, &to, allowed, RAYCAST_USE_COSTS, 256, 0);
        ray.ok()
            .filter(|(hit, _)| hit.t > 1.0)
            .map(|(hit, _)| hit.path_cost)
    };
    // Each stands on the polygon that begins there; the first may have been left out as it lies on the border of two.
    if let Some(first) = points.first_mut() {
        first.r#ref = start;
    }
    let mut at = 0;
    while let Some([a, b, c]) = points.get(at..at + 3) {
        let is_link =
            |point: &StraightPathPoint| point.flags & STRAIGHTPATH_OFFMESH_CONNECTION != 0;
        let shorter = !is_link(a)
            && !is_link(b)
            && cost(a.r#ref, a.pos, c.pos)
                .zip(Option::zip(
                    cost(a.r#ref, a.pos, b.pos),
                    cost(b.r#ref, b.pos, c.pos),
                ))
                .is_some_and(|(straight, (to, on))| straight <= (to + on) * 1.001);
        match shorter {
            true => {
                points.remove(at + 1);
                // The one before may now see farther too.
                at = at.saturating_sub(1);
            }
            false => at += 1,
        }
    }
}

/// The `Path` command, all places as the engine counts them now.
pub fn path(
    world: &World,
    [from, to]: [Vec3; 2],
    navmesh: Option<Id>,
) -> Result<Path, CommandError> {
    let all = world.resource::<Navmeshes>();
    let zero = world.resource::<Origin>();
    let bad = |text: String| CommandError::BadValue(text);
    let known: Vec<u64> = all.all.keys().map(|id| id.0).collect();
    if known.is_empty() {
        return Err(bad(
            "the scene has no Navmesh: put that component on an entity".into(),
        ));
    }
    if let Some(id) = navmesh.filter(|id| !all.all.contains_key(id)) {
        return Err(bad(format!(
            "entity {} has no Navmesh; those that have one: {known:?}",
            id.0
        )));
    }
    let asked = all
        .all
        .iter()
        .filter(|(id, _)| navmesh.is_none_or(|asked| asked == **id));
    let near = |at: Vec3| {
        asked
            .clone()
            .find(|(_, made)| all.near(made, at - made.offset(zero)).is_some())
            .map(|(_, made)| made)
    };
    let nowhere = |end: &str| {
        bad(format!(
            "`{end}` is not on or next to the ground of a navmesh; `cast` from above finds the ground, and `navmeshes` says how much of it they have"
        ))
    };
    let made = near(from).ok_or_else(|| nowhere("from"))?;
    let offset = made.offset(zero);
    let (start, from) = all.near(made, from - offset).expect("just found");
    let (end, to) = all.near(made, to - offset).ok_or_else(|| nowhere("to"))?;
    let failed = |error: Error| bad(error.to_string());
    let mut query = NavMeshQuery::new(&made.nav, NODES).map_err(failed)?;
    let allowed = Allowed(&all.rules, &made.nav);
    let mut way = Vec::new();
    let status = query
        .find_path(
            start,
            end,
            &from.into(),
            &to.into(),
            &allowed,
            &mut way,
            LONGEST,
        )
        .map_err(failed)?;
    let arrives = !status.has_detail(Status::PARTIAL_RESULT) && way.last() == Some(&end);
    let to = match arrives {
        true => to,
        // As near as it gets.
        false => {
            let last = *way.last().unwrap_or(&start);
            let (nearest, _) = query
                .closest_point_on_poly(last, &to.into())
                .map_err(failed)?;
            nearest.into()
        }
    };
    let mut points = Vec::new();
    (query.find_straight_path(&from.into(), &to.into(), &way, &mut points, LONGEST, 0))
        .map_err(failed)?;
    shorten(&query, &allowed, start, &mut points);
    let link = |polygon: PolyRef| {
        let (tile, _) = made.nav.tile_and_poly_by_ref(polygon).ok()?;
        Some(allowed.link(polygon, tile).id)
    };
    let places = points.iter().map(|point| Vec3::from(point.pos));
    let metres = (places.clone().zip(places.skip(1)))
        .map(|(a, b)| a.distance(b))
        .sum();
    let points = (points.iter())
        .map(|point| PathPoint {
            point: (Vec3::from(point.pos) + offset).into(),
            link: (point.flags & STRAIGHTPATH_OFFMESH_CONNECTION != 0)
                .then(|| link(point.r#ref))
                .flatten(),
        })
        .collect();
    Ok(Path {
        metres,
        arrives,
        points,
    })
}
