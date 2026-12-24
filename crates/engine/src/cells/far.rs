//! Cells that are not there, as one sees them from far away: the ground, and what stands on it, as one mesh each, with fewer
//! triangles the farther it is. So the land goes on where what is loaded ends. They are made beside the game from what the
//! cells hold, and kept nowhere. Nobody but the eye knows of them. Hierarchical levels of detail,
//! as Unreal's World Partition has them.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use locus_protocol::{Components, Id};

use super::{Cell, Known, Reader, Source, Spot, State, Streamed, eyes, grids};
use crate::Screen;
use crate::afar::{BLUR, Gallery, Meshes, NEAR, Print, Sketch, Studio, hang, ring};
use crate::edit::{History, Records};
use crate::ids::Ids;
use crate::instance::{Placed, stamp};
use crate::material::{self, Material};
use crate::model::{self, ASSETS, Looks, Model};
use crate::script::Project;
use crate::shape::{self, Shape, Surface};
use crate::terrain::scatter::{Scatter, Sown};
use crate::terrain::{Afar, Files, Ground, Terrain};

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

/// What was made of a cell.
struct Made {
    meshes: Meshes,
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

/// What decides which cells are seen, and how: what is there, the grids, and where the eyes are, to a few metres.
type Moment = (u64, Vec<(Id, Mat4)>, Vec<IVec3>);

#[derive(Resource, Default)]
pub struct Distance {
    seen: BTreeMap<Spot, Seen>,
    coming: BTreeMap<Spot, (Of, u32, Task<Made>)>,
    /// Whose files are looked at next.
    next: Option<Spot>,
    /// For what all has been made and shown.
    done: Option<Moment>,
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
    app.init_resource::<Gallery>()
        .init_resource::<Distance>()
        .add_systems(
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

/// Makes and shows what is missing. Whether nothing is.
pub fn settle(world: &mut World) -> bool {
    /// So many are made at once.
    const AT_ONCE: usize = 16;
    let grids = grids(world);
    if grids.is_empty() && world.resource::<Distance>().seen.is_empty() {
        return true;
    }
    let eyes = eyes(world);
    let places = grids.iter().map(|(id, _, at)| (*id, at.to_matrix()));
    let revision = world.resource::<History>().revision;
    let moment = (
        revision,
        places.collect(),
        eyes.iter().map(|eye| (eye / NEAR).as_ivec3()).collect(),
    );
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
            let from = place.affine().inverse();
            let from: Vec<Vec2> =
                (eyes.iter().map(|eye| from.transform_point3(*eye).xz())).collect();
            for spot in streamed.store.of_cells(id) {
                let known = &streamed.store.cells[spot];
                let middle = Cell::middle(spot.1, cells.size);
                let far = from.iter().map(|from| {
                    let beside = (from - middle.xz()).abs() - cells.size / 2.0;
                    beside.max(Vec2::ZERO).length()
                });
                let far = far.fold(f32::INFINITY, f32::min);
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
                studio: Studio::new(world),
                ring,
                // The nearest that one can come to it before there is a finer one.
                error: reach * BLUR * (1 << ring) as f32,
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
    let cell = world.resource::<Ids>().whole(id);
    let below = cell.and_then(|cell| world.get::<Children>(cell));
    below.into_iter().flatten().all(|entity| {
        let is_ground = world.get::<Terrain>(*entity).is_some();
        (!is_ground || world.get::<Ground>(*entity).is_some())
            && (world.get::<Model>(*entity).is_none() || !model::is_loading(world, *entity))
            && (world.get::<Children>(*entity).into_iter().flatten())
                .filter(|below| world.get::<Scatter>(**below).is_some())
                .all(|below| world.get::<Sown>(*below).is_some_and(|sown| sown.is_shown))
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
        hang(world, meshes, entity);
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

/// All that making a cell takes, for another thread.
struct Maker {
    reader: Reader,
    studio: Studio,
    ring: u32,
    /// How far off it may be, in metres.
    error: f32,
}

impl Maker {
    fn make(mut self) -> Made {
        let mut sketch = Sketch::default();
        // One that can't be read is told of by who has to show it.
        if let Ok((_, placed)) = self.reader.place() {
            self.fill(&placed, &mut sketch);
        }
        Made {
            meshes: sketch.finish(),
            files: self.studio.files,
        }
    }

    fn component<T: Reflect + TypePath>(&self, components: &Components) -> Option<T> {
        let kind = self.reader.kinds.find(T::short_type_path()).ok()?;
        let value = components.get(kind.name)?;
        let value = kind.read(&self.reader.registry.read(), value).ok()?;
        Some(*value.downcast().ok()?)
    }

    /// The colour that a `Material` gives in place of what is there.
    fn painted(&mut self, components: &Components) -> Option<Vec3> {
        let Material { file, .. } = self.component(components)?;
        self.studio.painted(&file)
    }

    fn fill(&mut self, placed: &BTreeMap<Id, Placed>, sketch: &mut Sketch) {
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
                self.ground(terrain, at, &scattered, sketch);
            }
            if components.contains_key("Scatter") {
                continue;
            }
            if let Some(Model(path)) = self.component(components)
                && let Some(model) = self.studio.model(&path)
            {
                let color = self.painted(components);
                sketch.stand(&model, color, [at], self.error);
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
                    sketch.colored.add(&simple, at, Some(color));
                }
            }
        }
    }

    fn ground(
        &mut self,
        terrain: Terrain,
        at: Affine3A,
        scattered: &[&Components],
        sketch: &mut Sketch,
    ) {
        for file in Afar::files(&terrain) {
            self.studio.note(&material::name_of(&file));
        }
        for surface in &terrain.surfaces {
            if !surface.material.is_empty() {
                self.studio.note(&material::name_of(&surface.material));
            }
        }
        let looks = Afar::looks(&terrain, &self.reader.registry.read(), &self.reader.project);
        let colors: Vec<Vec3> = looks.iter().map(|look| self.studio.mean(look)).collect();
        let assets = self.reader.project.join(ASSETS);
        let Ok(ground) = Afar::read(terrain, &self.studio.drafts, &assets) else {
            return;
        };
        ground.cover(&colors, at, self.ring, self.error, &mut sketch.colored);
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
            let Some(model) = self.studio.model(&path) else {
                continue;
            };
            let color = self.painted(components);
            let places = ground.places(&scatter).into_iter();
            let places = places.map(|place| at * place.compute_affine());
            sketch.stand(&model, color, places, self.error);
        }
    }
}
