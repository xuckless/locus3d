//! What navmeshes are made from: the triangles of all that is solid and never moves, and the areas and links laid over them.
//! Each tile asks for what is above and below it.
//!
//! A navmesh counts from its own middle, not from the engine's zero, which moves. So its numbers are small and stay, and what
//! it is made from is seen from there.

use avian3d::parry::bounding_volume::Aabb;
use avian3d::parry::shape::{Shape, SharedShape, TypedShape};
use avian3d::prelude::{Collider, RigidBody, Sensor};
use bevy::math::{Affine3A, DVec3};
use bevy::prelude::*;
use locus_protocol::Id;
use navmesh_rs::Error;
use navmesh_rs::bake::{GeometrySource, OffMeshSink, TriangleSink, VolumeSink};

use crate::ids::owner;
use crate::origin;

/// Corners around a round form.
const ROUND: u32 = 24;

/// The turn, size and place of an entity as seen from a place in the world.
pub fn seen_from(world: &World, entity: Entity, from: DVec3) -> Affine3A {
    let place = origin::true_place(world, entity);
    Affine3A::from_mat3_translation(
        place.matrix3.as_mat3(),
        (place.translation - from).as_vec3(),
    )
}

/// A box along the axes of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn around(points: impl IntoIterator<Item = Vec3>) -> Self {
        let none = Self {
            min: Vec3::INFINITY,
            max: Vec3::NEG_INFINITY,
        };
        (points.into_iter()).fold(none, |all, point| Self {
            min: all.min.min(point),
            max: all.max.max(point),
        })
    }

    /// Seen from above, as tiles are columns.
    fn meets(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        self.min.x <= max[0] && self.max.x >= min[0] && self.min.z <= max[2] && self.max.z >= min[2]
    }
}

/// One solid form that never moves.
#[derive(Clone)]
pub struct Piece {
    owner: Option<Id>,
    shape: SharedShape,
    /// In the world; the next two are seen from there.
    at: DVec3,
    place: Affine3A,
    pub bounds: Bounds,
}

impl PartialEq for Piece {
    fn eq(&self, other: &Self) -> bool {
        // Forms are never changed in place, so the same one says the same.
        let form = |piece: &Self| std::sync::Arc::as_ptr(&piece.shape.0).cast::<()>();
        form(self) == form(other)
            && (self.at, self.place, self.owner) == (other.at, other.place, other.owner)
    }
}

fn corners(min: Vec3, max: Vec3) -> impl Iterator<Item = Vec3> {
    (0..8).map(move |corner| {
        Vec3::select(
            BVec3::new(corner & 1 == 0, corner & 2 == 0, corner & 4 == 0),
            min,
            max,
        )
    })
}

impl Piece {
    /// None if the entity is not solid, or of a body that moves.
    pub fn of(world: &World, entity: Entity) -> Option<Self> {
        let collider = world.get::<Collider>(entity)?;
        if world.get::<Sensor>(entity).is_some() {
            return None;
        }
        let up = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
        let mut line = std::iter::successors(Some(entity), up);
        let body = line.find_map(|entity| world.get::<RigidBody>(entity))?;
        if !body.is_static() {
            return None;
        }
        let shape = collider.shape().clone();
        let at = origin::true_place(world, entity).translation;
        let place = seen_from(world, entity, at);
        let local = shape.compute_local_aabb();
        let bounds = corners(local.mins, local.maxs).map(|corner| place.transform_point3(corner));
        Some(Self {
            owner: owner(world, entity),
            bounds: Bounds::around(bounds),
            shape,
            at,
            place,
        })
    }

    pub fn seen_from(&self, from: DVec3) -> Self {
        let by = (self.at - from).as_vec3();
        let mut seen = self.clone();
        seen.at = from;
        seen.place.translation += Vec3A::from(by);
        seen.bounds = Bounds {
            min: self.bounds.min + by,
            max: self.bounds.max + by,
        };
        seen
    }

    /// The same in every run, whatever number Bevy gave the entity.
    pub fn order(&self) -> (Option<Id>, [u64; 3], [u32; 6]) {
        let Bounds { min, max } = self.bounds;
        let [a, b, c] = min.to_array().map(f32::to_bits);
        let [d, e, f] = max.to_array().map(f32::to_bits);
        let at = self.at.to_array().map(f64::to_bits);
        (self.owner, at, [a, b, c, d, e, f])
    }
}

/// A box on whose ground another cost counts, or nobody walks.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub id: Id,
    /// From above, at its lower side.
    pub corners: [Vec3; 4],
    pub bottom: f32,
    pub top: f32,
    /// As the baker numbers them; 0 is no ground at all.
    pub number: u8,
}

impl Area {
    pub fn bounds(&self) -> Bounds {
        Bounds::around(self.corners)
    }
}

/// A way that no ground makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub number: u32,
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
    pub both_ways: bool,
}

/// All that a job may ask for, as it was when that began.
pub struct Source {
    pub pieces: Vec<Piece>,
    pub areas: Vec<Area>,
    pub links: Vec<Link>,
    /// The tiles go beyond it.
    pub bounds: Bounds,
    /// The inside of a solid form is cut into layers less than a walker's height apart, so that it holds no ground.
    pub layer: f32,
}

impl GeometrySource for Source {
    fn triangles(&self, min: [f32; 3], max: [f32; 3], out: &mut TriangleSink) -> Result<(), Error> {
        let mut number = 0;
        let mut result = Ok(());
        for piece in &self.pieces {
            if !piece.bounds.meets(min, max) {
                continue;
            }
            let column = Aabb::new(
                Vec3::from(min).with_y(piece.bounds.min.y),
                Vec3::from(max).with_y(piece.bounds.max.y),
            );
            let mut push = |triangle: [Vec3; 3]| {
                number += 1;
                if result.is_ok() {
                    result = out.push(number, triangle.map(Vec3::into), None);
                }
            };
            cut(&*piece.shape.0, piece.place, &column, self.layer, &mut push);
        }
        result
    }

    fn volumes(&self, min: [f32; 3], max: [f32; 3], out: &mut VolumeSink) -> Result<(), Error> {
        let mut number = 0;
        let mut push = |corners: [Vec3; 4], bottom: f32, top: f32, area: u8| {
            number += 1;
            let corners = corners.map(<[f32; 3]>::from);
            out.push(number, corners.as_flattened(), bottom, top, area)
        };
        for area in &self.areas {
            push(area.corners, area.bottom, area.top, area.number)?;
        }
        let (from, to) = (Vec3::from(min), Vec3::from(max));
        let Bounds { min, max } = self.bounds;
        for (from, to) in [
            (from.with_x(max.x), to),
            (from.with_z(max.z), to),
            (from, to.with_x(min.x)),
            (from, to.with_z(min.z)),
        ] {
            if from.x < to.x && from.z < to.z {
                push(rectangle(from, to), from.y, to.y, 0)?;
            }
        }
        Ok(())
    }

    fn off_mesh(&self, _: [f32; 3], _: [f32; 3], out: &mut OffMeshSink) -> Result<(), Error> {
        for (number, link) in (1..).zip(&self.links) {
            out.push(
                number,
                link.from.into(),
                link.to.into(),
                link.radius,
                super::OPEN,
                super::PLAIN,
                link.both_ways,
                link.number,
            )?;
        }
        Ok(())
    }
}

/// The corners of a box from above, in turn.
pub fn rectangle(min: Vec3, max: Vec3) -> [Vec3; 4] {
    [
        min,
        vec3(min.x, min.y, max.z),
        vec3(max.x, min.y, max.z),
        vec3(max.x, min.y, min.z),
    ]
}

/// Hands on the triangles of a form that are near a column of the world, and layers through what has an inside. Which form
/// becomes which triangles is after avian_rerecast 0.7.1 (src/collider_to_trimesh.rs;
/// https://github.com/janhohenheim/rerecast, MIT or Apache-2.0).
fn cut(
    shape: &dyn Shape,
    place: Affine3A,
    column: &Aabb,
    layer: f32,
    push: &mut impl FnMut([Vec3; 3]),
) {
    // A mirrored form would show its inside.
    let mirrored = place.matrix3.determinant() < 0.0;
    let turned = |[a, b, c]: [Vec3; 3]| if mirrored { [a, c, b] } else { [a, b, c] };
    let placed = |triangle: [Vec3; 3]| turned(triangle.map(|at| place.transform_point3(at)));
    let within = || {
        let back = place.inverse();
        let corners = corners(column.mins, column.maxs).map(|at| back.transform_point3(at));
        let Bounds { min, max } = Bounds::around(corners);
        Aabb::new(min, max)
    };
    let (corners, triangles) = match shape.as_typed_shape() {
        TypedShape::TriMesh(mesh) => {
            for number in mesh.bvh().intersect_aabb(&within()) {
                let triangle = mesh.triangle(number);
                push(placed([triangle.a, triangle.b, triangle.c]));
            }
            return;
        }
        TypedShape::HeightField(field) => {
            field.map_elements_in_local_aabb(&within(), &mut |_, triangle| {
                let [a, b, c] = placed([triangle.a, triangle.b, triangle.c]);
                // Ground is walked on from above only.
                let faces_up = (b - a).cross(c - a).y > 0.0;
                push(if faces_up { [a, b, c] } else { [a, c, b] });
            });
            return;
        }
        TypedShape::Compound(all) => {
            for (at, shape) in all.shapes() {
                let at = Affine3A::from_rotation_translation(at.rotation, at.translation);
                cut(&*shape.0, place * at, column, layer, push);
            }
            return;
        }
        TypedShape::Triangle(triangle) => {
            push(placed([triangle.a, triangle.b, triangle.c]));
            return;
        }
        TypedShape::Cuboid(form) => form.to_trimesh(),
        TypedShape::ConvexPolyhedron(form) => form.to_trimesh(),
        TypedShape::Ball(form) => form.to_trimesh(ROUND, ROUND / 2),
        TypedShape::Capsule(form) => form.to_trimesh(ROUND, ROUND / 2),
        TypedShape::Cylinder(form) => form.to_trimesh(ROUND),
        TypedShape::Cone(form) => form.to_trimesh(ROUND),
        // No Solid makes any other.
        _ => return,
    };
    let triangles: Vec<[Vec3; 3]> = (triangles.into_iter())
        .map(|triangle| placed(triangle.map(|corner| corners[corner as usize])))
        .collect();
    triangles.iter().copied().for_each(&mut *push);
    let Bounds { min, max } = Bounds::around(triangles.iter().flatten().copied());
    let middle = min.midpoint(max);
    let count = ((max.y - min.y) / layer).ceil() as u32;
    for number in 1..count {
        let height = min.y + (max.y - min.y) * number as f32 / count as f32;
        for triangle in &triangles {
            let [a, b, c] = *triangle;
            let crosses = |from: Vec3, to: Vec3| {
                let part = (height - from.y) / (to.y - from.y);
                ((from.y < height) != (to.y < height)).then(|| from.lerp(to, part).with_y(height))
            };
            let mut ends = [(a, b), (b, c), (c, a)]
                .into_iter()
                .filter_map(|(from, to)| crosses(from, to));
            if let (Some(from), Some(to)) = (ends.next(), ends.next()) {
                let middle = middle.with_y(height);
                // Facing down, it is a ceiling and no floor.
                let faces_up = (from - middle).cross(to - middle).y > 0.0;
                push(if faces_up {
                    [middle, to, from]
                } else {
                    [middle, from, to]
                });
            }
        }
    }
}
