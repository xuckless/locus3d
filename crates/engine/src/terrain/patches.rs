//! The copies of a `Scatter` as they are seen. Those that stand beside each other are a patch: near the eye each copy is
//! there by itself, as fine as the model, and farther away all of a patch are one mesh, simpler the farther it is. A forest
//! of a hundred thousand trees is some thousand things to draw then. What is hit by a line is always the model itself.

use bevy::camera::visibility::VisibilityRange;
use bevy::math::Affine3A;
use bevy::mesh::Indices;
use bevy::picking::mesh_picking::ray_cast::{Backfaces, RayMeshHit, ray_mesh_intersection};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use locus_protocol::Hit;

use super::scatter::{Copied, Scatter, Sown, What};
use crate::Screen;
use crate::afar::{self, BLUR, Drawn, Meshes, NEAR, Sketch, Studio, hang, ring};
use crate::cameras::place;
use crate::cells;
use crate::ids::SceneId;
use crate::material::Material;
use crate::model::{Looks, Model, Part, first_mesh_of};

/// Copies along the side of a patch, where they are as dense as they may.
pub const SIDE: u32 = 8;

#[derive(Default)]
pub struct Patch {
    /// Around its copies, as the terrain sees them.
    pub low: Vec3,
    pub high: Vec3,
    /// Its copies are not where they were when it was made.
    pub is_old: bool,
    shown: Shown,
    pub coming: Option<(u32, Task<Meshes>)>,
}

#[derive(Default)]
enum Shown {
    #[default]
    Nothing,
    /// Each copy by itself.
    Near(Vec<Entity>),
    /// All as one, for how often the distance has doubled.
    Far(u32, Entity),
}

/// What the model is from afar, with the colour that a `Material` gives it. None if it has no such form.
pub type Afar = Option<(Drawn, Option<Vec3>)>;

/// It is read beside the game.
#[derive(Default)]
pub enum Form {
    #[default]
    Unknown,
    Coming(Task<Afar>),
    Known(Afar),
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (|world: &mut World| {
            settle(world);
        })
        .run_if(|screen: Res<Screen>| matches!(*screen, Screen::Window | Screen::Editor)),
    );
}

impl Patch {
    /// The cells of the patch at `key` that a grid with so many cells along X has.
    pub fn cells([x, z]: [u32; 2], across: u32) -> impl Iterator<Item = u32> {
        let along = (x * SIDE)..((x + 1) * SIDE).min(across);
        (z * SIDE..(z + 1) * SIDE).flat_map(move |z| along.clone().map(move |x| z * across + x))
    }

    pub fn key(cell: u32, across: u32) -> [u32; 2] {
        [cell % across / SIDE, cell / across / SIDE]
    }

    /// Takes away what is shown of it.
    pub fn clear(&mut self, world: &mut World) {
        self.coming = None;
        for entity in match std::mem::take(&mut self.shown) {
            Shown::Nothing => Vec::new(),
            Shown::Near(all) => all,
            Shown::Far(_, one) => vec![one],
        } {
            world.despawn(entity);
        }
    }

    fn far(&self, eyes: &[Vec3]) -> f32 {
        let far = |eye: &Vec3| eye.distance(eye.clamp(self.low, self.high));
        eyes.iter().map(far).fold(f32::INFINITY, f32::min)
    }
}

/// Shows the copies as they should be seen now. Whether all are.
pub fn settle(world: &mut World) -> bool {
    let mut scatters = world.query::<(Entity, &Scatter, &Sown)>();
    let all: Vec<(Entity, Scatter)> = (scatters.iter(world))
        .map(|(entity, scatter, _)| (entity, scatter.clone()))
        .collect();
    if all.is_empty() {
        return true;
    }
    let eyes = cells::eyes(world);
    let mut is_all = true;
    for (entity, scatter) in all {
        let from = place(world, entity).affine().inverse();
        let eyes: Vec<Vec3> = eyes.iter().map(|eye| from.transform_point3(*eye)).collect();
        let moment = eyes.iter().map(|eye| (eye / NEAR).as_ivec3()).collect();
        if world
            .get::<Sown>(entity)
            .and_then(|sown| sown.done.as_ref())
            == Some(&moment)
        {
            continue;
        }
        let mut sown = (world.entity_mut(entity).take::<Sown>()).expect("just seen");
        let is_done = tend(world, entity, &scatter, &mut sown, &eyes);
        sown.done = is_done.then_some(moment);
        sown.is_shown |= is_done;
        is_all &= is_done;
        world.entity_mut(entity).insert(sown);
    }
    is_all
}

fn tend(
    world: &mut World,
    entity: Entity,
    scatter: &Scatter,
    sown: &mut Sown,
    eyes: &[Vec3],
) -> bool {
    /// So many are made at once.
    const AT_ONCE: usize = 16;
    if let Form::Unknown = sown.form {
        let mut studio = Studio::new(world);
        let path = world.get::<Model>(entity).map(|model| model.0.clone());
        let file = (world.get::<Material>(entity)).map(|material| material.file.clone());
        sown.form = Form::Coming(AsyncComputeTaskPool::get().spawn(async move {
            let model = studio.model(&path?)?;
            Some((model, file.and_then(|file| studio.painted(&file))))
        }));
    }
    if let Form::Coming(task) = &mut sown.form {
        let Some(form) = block_on(poll_once(task)) else {
            return false;
        };
        sown.form = Form::Known(form);
    }
    let Form::Known(form) = &sown.form else {
        unreachable!("it has just come");
    };
    // Around the nearest copies, however the eye moves before it looks again.
    let near = (form.as_ref()).map_or(f32::INFINITY, |((_, still), _)| {
        afar::near(still) * scatter.scale.y + NEAR
    });
    let mut wanted = Vec::new();
    let mut is_all = true;
    let mut is_new = false;
    for (key, patch) in &mut sown.patches {
        if let Some((ring, task)) = &mut patch.coming
            && let Some(meshes) = block_on(poll_once(task))
        {
            let ring = *ring;
            patch.clear(world);
            let middle = Transform::from_translation(patch.low.midpoint(patch.high));
            let one = (Copied, Part, middle, Visibility::Inherited, ChildOf(entity));
            let one = world.spawn(one).id();
            hang(world, meshes, one);
            if let Some(range) = scatter.range() {
                let parts = world.get::<Children>(one).map(|parts| parts.to_vec());
                for part in parts.into_iter().flatten() {
                    world.entity_mut(part).insert(range.clone());
                }
            }
            patch.shown = Shown::Far(ring, one);
            patch.is_old = false;
            is_new = true;
        }
        let far = patch.far(eyes);
        let is_near = matches!(patch.shown, Shown::Near(_));
        // One that is there by itself stays so until it is well past the border.
        let border = if is_near { near * 1.1 } else { near };
        if scatter.sight > 0.0 && far > scatter.sight {
            patch.clear(world);
        } else if far <= border {
            if !is_near || patch.is_old {
                patch.clear(world);
                let copies =
                    Patch::cells(*key, sown.across).filter_map(|cell| sown.copies.get(&cell));
                let all = copies.flat_map(|copy| {
                    let pieces = sown.pieces.iter();
                    pieces.filter_map(|piece| match &piece.what {
                        What::Seen(look, _) => Some((look.clone(), copy.at * piece.at)),
                        What::Felt(_) => None,
                    })
                });
                let mut there = Vec::new();
                for ((mesh, material, levels), at) in all {
                    let place = Transform::from_matrix(at.into());
                    // As a `Part` it does not count for what the scene is made of.
                    let one = (Copied, Part, mesh, material, place, ChildOf(entity));
                    let mut one = world.spawn((one, Visibility::Inherited));
                    if let Some(levels) = levels {
                        one.insert(levels);
                    }
                    if let Some(range) = scatter.range() {
                        one.insert(range);
                    }
                    there.push(one.id());
                }
                patch.shown = Shown::Near(there);
                patch.is_old = false;
                is_new = true;
            }
            patch.coming = None;
        } else {
            let now = match patch.shown {
                Shown::Far(now, _) => Some(now),
                Shown::Near(_) | Shown::Nothing => None,
            };
            let ring = ring(far, near, now);
            if patch.is_old || now != Some(ring) {
                is_all = false;
                if !matches!(patch.coming, Some((coming, _)) if coming == ring) {
                    wanted.push((far, *key, ring));
                }
            } else {
                // It may have been on its way to another ring when the eye went back.
                patch.coming = None;
            }
        }
    }
    let patches = sown.patches.values();
    let at_work = patches.filter(|patch| patch.coming.is_some()).count();
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, key, ring) in wanted.into_iter().take(AT_ONCE.saturating_sub(at_work)) {
        let (model, color) = form.clone().expect("without it all are near");
        let patch = sown.patches.get_mut(&key).expect("just seen");
        // From the middle of the patch, where numbers are small.
        let middle = Affine3A::from_translation(-patch.low.midpoint(patch.high));
        let copies = Patch::cells(key, sown.across).filter_map(|cell| sown.copies.get(&cell));
        let copies: Vec<Affine3A> = copies.map(|copy| middle * copy.at).collect();
        let error = near * BLUR * (1 << ring) as f32;
        let task = AsyncComputeTaskPool::get().spawn(async move {
            let mut sketch = Sketch::default();
            sketch.stand(&model, color, copies, error);
            sketch.finish()
        });
        patch.coming = Some((ring, task));
    }
    if is_new {
        world.resource_mut::<Looks>().given += 1;
    }
    is_all
}

/// Where a line meets a copy first, whether that is shown by itself or not, but for those of some entities and of what is
/// below them.
pub fn first_hit(world: &mut World, ray: Ray3d, but: &[Entity]) -> Option<Hit> {
    let mut scatters = world.query::<(Entity, &SceneId, &Sown, &InheritedVisibility)>();
    let meshes = world.resource::<Assets<Mesh>>();
    let mut first: Option<Hit> = None;
    for (entity, id, sown, visible) in scatters.iter(world) {
        let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
        let mut line = std::iter::successors(Some(entity), above);
        if !visible.get() || line.any(|entity| but.contains(&entity)) {
            continue;
        }
        let place = place(world, entity).affine();
        let from = place.inverse();
        let start = from.transform_point3(ray.origin);
        // As long as it is, so that distances stay those of the world.
        let way = from.transform_vector3(*ray.direction);
        for (key, patch) in &sown.patches {
            let (a, b) = ((patch.low - start) / way, (patch.high - start) / way);
            let enters = a.min(b).max_element();
            let leaves = a.max(b).min_element();
            let nearest = first.as_ref().map_or(f32::INFINITY, |hit| hit.distance);
            if !(enters <= leaves && leaves >= 0.0 && enters <= nearest) {
                continue;
            }
            for copy in Patch::cells(*key, sown.across).filter_map(|cell| sown.copies.get(&cell)) {
                let to = Vec3::from(copy.at.translation) - start;
                let along = (to.dot(way) / way.length_squared()).max(0.0);
                if to.distance(way * along) > sown.radius * copy.at.matrix3.x_axis.length() {
                    continue;
                }
                for piece in &sown.pieces {
                    let What::Seen((mesh, _, levels), _) = &piece.what else {
                        continue;
                    };
                    let mesh = meshes.get(first_mesh_of(mesh, levels.as_ref()));
                    let hit = mesh.and_then(|mesh| meet(mesh, &(place * copy.at * piece.at), ray));
                    if let Some(hit) = hit
                        && first
                            .as_ref()
                            .is_none_or(|first| hit.distance < first.distance)
                    {
                        first = Some(Hit {
                            id: id.0,
                            point: hit.point.into(),
                            normal: hit.normal.into(),
                            distance: hit.distance,
                        });
                    }
                }
            }
        }
    }
    first
}

/// Where a line meets a mesh, as Bevy's `MeshRayCast` has it for the mesh of an entity.
fn meet(mesh: &Mesh, at: &Affine3A, ray: Ray3d) -> Option<RayMeshHit> {
    let places = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL);
    let normals = normals.and_then(|normals| normals.as_float3());
    let cull = Backfaces::Cull;
    match mesh.indices() {
        Some(Indices::U16(all)) => {
            ray_mesh_intersection(ray, at, places, normals, Some(all), None, cull)
        }
        Some(Indices::U32(all)) => {
            ray_mesh_intersection(ray, at, places, normals, Some(all), None, cull)
        }
        None => ray_mesh_intersection::<u32>(ray, at, places, normals, None, None, cull),
    }
}

impl Scatter {
    /// From where on a copy is no longer seen, which fades before that.
    fn range(&self) -> Option<VisibilityRange> {
        (self.sight > 0.0).then_some(VisibilityRange {
            start_margin: 0.0..0.0,
            end_margin: self.sight * 0.9..self.sight,
            use_aabb: false,
        })
    }
}
