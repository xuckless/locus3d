//! Seeing the scene without a picture: what a camera has in view, what a line hits, and which entities are chosen.

use bevy::camera::primitives::Aabb;
use bevy::ecs::system::SystemState;
use bevy::math::Affine3A;
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use locus_protocol::{CommandError, Hit, Id, Picked, Seen, Viewpoint};

use crate::afar::Painted;
use crate::cameras;
use crate::ids::{Ids, SceneId, owner};
use crate::levels::Far;
use crate::terrain::scatter::{Copied, Sown};
use crate::terrain::{self, Tile, patches};

/// The chosen entities, in the order they were chosen.
#[derive(Resource, Default)]
pub struct Selection(pub Vec<Id>);

pub fn select(world: &mut World, ids: Vec<Id>) -> Result<(), CommandError> {
    let known = world.resource::<Ids>();
    let mut chosen = Vec::new();
    for id in ids {
        known.get(id).ok_or(CommandError::NoEntity(id))?;
        if !chosen.contains(&id) {
            chosen.push(id);
        }
    }
    world.resource_mut::<Selection>().0 = chosen;
    Ok(())
}

/// A place to look from and the optics, enough to go from the picture to the world and back.
#[derive(Clone, Debug)]
pub struct Sight {
    pub pose: Transform,
    pub projection: Projection,
    /// The picture's, in pixels.
    pub size: Vec2,
}

impl Sight {
    /// From the viewpoint or, without one, through a camera of the scene: the one that is named, or that shows the game.
    pub fn new(
        world: &mut World,
        from: Option<Viewpoint>,
        camera: Option<Id>,
    ) -> Result<Self, CommandError> {
        let size = cameras::view_size(world);
        let camera = match camera {
            Some(id) => Some(cameras::of(world, id)?),
            None => cameras::scene_camera(world),
        };
        let pose = match (from, camera) {
            (Some(viewpoint), _) => pose(viewpoint)?,
            (None, Some(camera)) => world
                .get::<GlobalTransform>(camera)
                .expect("cameras have a place")
                .compute_transform(),
            (None, None) => {
                return Err(CommandError::NoView(
                    "the scene has no Camera3d; add one, or say where to look from".into(),
                ));
            }
        };
        let projection = camera
            .and_then(|camera| world.get::<Projection>(camera))
            .cloned();
        Ok(Self::of(pose, projection.unwrap_or_default(), size))
    }

    pub fn of(pose: Transform, mut projection: Projection, size: Vec2) -> Self {
        projection.update(size.x, size.y);
        Self {
            pose,
            projection,
            size,
        }
    }

    fn clip_from_world(&self) -> Mat4 {
        self.projection.get_clip_from_view() * self.pose.compute_affine().inverse()
    }

    /// The line of sight through a point of the picture.
    fn ray(&self, point: Vec2) -> Option<Ray3d> {
        let ndc = (point / self.size * 2.0 - 1.0) * vec2(1.0, -1.0);
        let world_from_clip = self.clip_from_world().inverse();
        // Bevy's depth is 1 at the near plane and falls with the distance.
        let [near, beyond] =
            [1.0, 0.5].map(|depth| world_from_clip.project_point3(ndc.extend(depth)));
        Some(Ray3d::new(near, Dir3::new(beyond - near).ok()?))
    }

    /// Where a place is in the picture, if it is before the camera.
    pub fn point(&self, at: Vec3) -> Option<Vec2> {
        let clip = self.clip_from_world() * at.extend(1.0);
        (clip.w > 0.0).then(|| (clip.xy() / clip.w * vec2(1.0, -1.0) + 1.0) / 2.0 * self.size)
    }

    /// The part of the picture that a box covers, given by its corners.
    fn rect(&self, corners: [Vec3; 8]) -> Option<Rect> {
        let clip_from_world = self.clip_from_world();
        let corners = corners.map(|corner| clip_from_world * corner.extend(1.0));
        // How far beyond the near plane.
        let depth = |corner: Vec4| corner.w - corner.z;
        let mut seen: Vec<Vec4> = corners
            .into_iter()
            .filter(|corner| depth(*corner) >= 0.0)
            .collect();
        // Where an edge passes through the near plane. Corners whose numbers differ in one bit share an edge.
        for a in 0..8 {
            for b in [1, 2, 4].map(|bit| a | bit).into_iter().filter(|b| *b != a) {
                let (from, to) = (depth(corners[a]), depth(corners[b]));
                if (from < 0.0) != (to < 0.0) {
                    seen.push(corners[a].lerp(corners[b], from / (from - to)));
                }
            }
        }
        let points = seen
            .iter()
            .map(|clip| (clip.xy() / clip.w * vec2(1.0, -1.0) + 1.0) / 2.0 * self.size);
        let (min, max) = points.fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(min, max), point| {
            (min.min(point), max.max(point))
        });
        let rect = Rect { min, max }.intersect(Rect::from_corners(Vec2::ZERO, self.size));
        (min.is_finite() && rect.width() > 0.0 && rect.height() > 0.0).then_some(rect)
    }
}

fn pose(viewpoint: Viewpoint) -> Result<Transform, CommandError> {
    let (eye, at) = (Vec3::from(viewpoint.eye), Vec3::from(viewpoint.at));
    if (at - eye).try_normalize().is_none() {
        return Err(CommandError::BadValue(
            "`at` must be another point than `eye`".into(),
        ));
    }
    Ok(Transform::from_translation(eye).looking_at(at, Vec3::Y))
}

/// Of a box around a part, in the world. Two whose numbers differ in one bit share an edge.
fn corners(aabb: &Aabb, place: &Affine3A) -> [Vec3; 8] {
    std::array::from_fn(|corner| {
        let side = |bit: usize| if corner & bit == 0 { -1.0 } else { 1.0 };
        let corner = aabb.center + aabb.half_extents * vec3a(side(1), side(2), side(4));
        place.transform_point3(corner.into())
    })
}

/// The least and the greatest of the points' coordinates.
fn span(points: &[Vec3]) -> (Vec3, Vec3) {
    (points.iter()).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(min, max), point| {
        (min.min(*point), max.max(*point))
    })
}

/// The least and the greatest corner of a box around these entities and all below them.
pub fn bounds(world: &World, ids: &[Id]) -> Result<(Vec3, Vec3), CommandError> {
    /// From its place to each side of an entity that has no bounds, such as a light.
    const SMALL: f32 = 0.25;
    let mut points = Vec::new();
    for id in ids {
        let entity = world
            .resource::<Ids>()
            .get(*id)
            .ok_or(CommandError::NoEntity(*id))?;
        let count = points.len();
        let mut parts = vec![entity];
        while let Some(part) = parts.pop() {
            if world.get::<Far>(part).is_some() || world.get::<Copied>(part).is_some() {
                continue;
            }
            parts.extend(world.get::<Children>(part).into_iter().flatten());
            let Some(place) = world.get::<GlobalTransform>(part) else {
                continue;
            };
            let place = place.affine();
            if let Some(aabb) = world.get(part) {
                points.extend(corners(aabb, &place));
            }
            let copies = world.get::<Sown>(part).into_iter().flat_map(Sown::boxes);
            points.extend(copies.flat_map(|(aabb, at)| corners(aabb, &(place * at))));
        }
        if points.len() == count {
            let place = world
                .get::<GlobalTransform>(entity)
                .map_or(Vec3::ZERO, GlobalTransform::translation);
            points.extend([place - SMALL, place + SMALL]);
        }
    }
    match points.is_empty() {
        true => Err(CommandError::BadValue(
            "`ids` must name at least one entity".into(),
        )),
        false => Ok(span(&points)),
    }
}

pub fn look(
    world: &mut World,
    from: Option<Viewpoint>,
    camera: Option<Id>,
) -> Result<Vec<Seen>, CommandError> {
    let sight = Sight::new(world, from, camera)?;
    type OfPart<'a> = (
        Entity,
        &'a Aabb,
        &'a GlobalTransform,
        &'a InheritedVisibility,
    );
    type IsItself = (Without<Far>, Without<Copied>, Without<Painted>);
    let mut parts = world.query_filtered::<OfPart, IsItself>();
    let mut scatters = world.query::<(&SceneId, &Sown, &GlobalTransform, &InheritedVisibility)>();
    /// Of all parts of one entity.
    struct Extent {
        rect: Rect,
        min: Vec3,
        max: Vec3,
    }
    let mut extents: HashMap<Id, Extent> = HashMap::default();
    let own = (parts.iter(world)).filter(|(.., visible)| visible.get());
    let own = own.filter_map(|(entity, aabb, place, _)| {
        Some((owner(world, entity)?, corners(aabb, &place.affine())))
    });
    let copied = (scatters.iter(world)).filter(|(.., visible)| visible.get());
    let copied = copied.flat_map(|(id, sown, place, _)| {
        let boxes = sown.boxes();
        boxes.map(|(aabb, at)| (id.0, corners(aabb, &(place.affine() * at))))
    });
    for (id, corners) in own.chain(copied) {
        let Some(rect) = sight.rect(corners) else {
            continue;
        };
        let (min, max) = span(&corners);
        (extents.entry(id))
            .and_modify(|all| {
                all.rect = all.rect.union(rect);
                all.min = all.min.min(min);
                all.max = all.max.max(max);
            })
            .or_insert(Extent { rect, min, max });
    }
    let mut seen: Vec<Seen> = (extents.into_iter())
        .map(|(id, Extent { rect, min, max })| Seen {
            id,
            name: name(world, id),
            rect: [rect.min.x, rect.min.y, rect.max.x, rect.max.y],
            distance: min.midpoint(max).distance(sight.pose.translation),
        })
        .collect();
    seen.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.id.cmp(&b.id)));
    Ok(seen)
}

fn name(world: &World, id: Id) -> Option<String> {
    let entity = world.resource::<Ids>().get(id)?;
    world.get::<Name>(entity).map(ToString::to_string)
}

/// The line of sight through a point of the view the person or agent has: the editor's own while editing in it, else the
/// scene's.
pub fn view_ray(world: &mut World, point: Vec2) -> Result<Option<Ray3d>, CommandError> {
    let sight = match cameras::eye_in_use(world) {
        Some(eye) => {
            let (pose, projection) = world
                .query::<(&Transform, &Projection)>()
                .get(world, eye)
                .expect("a camera");
            let (pose, projection) = (*pose, projection.clone());
            Sight::of(pose, projection, cameras::view_size(world))
        }
        None => Sight::new(world, None, None)?,
    };
    Ok(sight.ray(point))
}

/// What is at a point of the view: an entity or the ground.
pub fn pick(world: &mut World, point: Vec2) -> Result<Option<Picked>, CommandError> {
    let Some(ray) = view_ray(world, point)? else {
        return Ok(None);
    };
    if let Some(hit) = first_hit(world, ray) {
        return Ok(Some(Picked {
            id: Some(hit.id),
            point: hit.point,
            normal: hit.normal,
        }));
    }
    /// Just below the horizon the ground is seen farther away than anyone means.
    const FARTHEST: f32 = 1000.0;
    let ground = ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y));
    let ground = ground.filter(|distance| *distance <= FARTHEST);
    Ok(ground.map(|distance| Picked {
        id: None,
        point: ray.get_point(distance).with_y(0.0).into(),
        normal: Vec3::Y.into(),
    }))
}

pub fn cast(world: &mut World, from: Vec3, direction: Vec3) -> Result<Option<Hit>, CommandError> {
    let direction = Dir3::new(direction).map_err(|_| {
        CommandError::BadValue("`direction` must not be zero, such as [0, -1, 0] for down".into())
    })?;
    Ok(first_hit(world, Ray3d::new(from, direction)))
}

/// Of the scene's visible entities, each with the parts that make it up.
pub fn first_hit(world: &mut World, ray: Ray3d) -> Option<Hit> {
    first_hit_beside(world, ray, &[])
}

/// The same, as if some and what is below them were not there.
pub fn first_hit_beside(world: &mut World, ray: Ray3d, but: &[Entity]) -> Option<Hit> {
    let hits = [
        first_mesh(world, ray, but),
        patches::first_hit(world, ray, but),
        terrain::first_hit(world, ray),
    ];
    (hits.into_iter().flatten()).min_by(|a, b| a.distance.total_cmp(&b.distance))
}

fn first_mesh(world: &mut World, ray: Ray3d, but: &[Entity]) -> Option<Hit> {
    let mut state = SystemState::<(
        MeshRayCast,
        Query<(Option<&ChildOf>, Has<SceneId>), (Without<Tile>, Without<Far>, Without<Copied>)>,
    )>::new(world);
    let (entity, hit) = {
        let (mut rays, parents) = state.get(world).ok()?;
        let in_scene = |mut entity| {
            let mut found = false;
            // All the way up only if there is something to leave out.
            while !but.contains(&entity) {
                match parents.get(entity) {
                    Ok((_, true)) if but.is_empty() => return true,
                    Ok((Some(child), is_scene)) => {
                        found |= is_scene;
                        entity = child.parent();
                    }
                    Ok((None, is_scene)) => return found || is_scene,
                    Err(_) => return found,
                }
            }
            false
        };
        // Not only what the last frame's cameras had in view: there may be none.
        let settings = MeshRayCastSettings::default()
            .with_visibility(RayCastVisibility::Visible)
            .with_filter(&in_scene);
        rays.cast_ray(ray, &settings).first().cloned()?
    };
    Some(Hit {
        id: owner(world, entity)?,
        point: hit.point.into(),
        normal: hit.normal.into(),
        distance: hit.distance,
    })
}
