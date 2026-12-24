//! What people and agents say about an entity's look and body, and the Bevy and Avian components derived from it.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use avian3d::prelude::{Collider, Mass as BodyMass, RigidBody, Sensor, TrimeshFlags};
use bevy::mesh::{MeshVertexAttribute, VertexAttributeValues};
use bevy::prelude::*;
use locus_cook::still::Simple;
use locus_protocol::Components;
use serde_json::json;

use crate::author;
use crate::character::{self, Character, Stance};
use crate::ids::owner;
use crate::instance::Inner;
use crate::model::{self, Model, Part};
use crate::terrain::scatter::{self, Scatter};
use crate::{material, terrain};

/// The form of an entity, seen and, with a `Solid`, felt. Sizes are in metres.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub enum Shape {
    Cuboid {
        size: Vec3,
    },
    Sphere {
        radius: f32,
    },
    /// `length` is that of the straight part, without the round ends.
    Capsule {
        radius: f32,
        length: f32,
    },
    Cylinder {
        radius: f32,
        height: f32,
    },
    /// Flat, facing up.
    Plane {
        size: Vec2,
    },
}

impl Default for Shape {
    fn default() -> Self {
        Self::Cuboid { size: Vec3::ONE }
    }
}

/// What a `Shape` is made of, in numbers. A `Material` takes its place.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Surface {
    pub base_color: Color,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: LinearRgba,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            base_color: Color::srgb(0.8, 0.8, 0.8),
            metallic: 0.0,
            roughness: 0.5,
            emissive: LinearRgba::BLACK,
        }
    }
}

/// What other bodies bump into. It takes part in physics on an entity with a `RigidBody`, or on a child of one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub enum Solid {
    /// The entity's own `Shape`. Without one, the meshes of its `Model`, or those it has as a node of one: their triangles
    /// for a body that is Static, and their convex hull for one that moves.
    #[default]
    AsSeen,
    /// Another form than the one seen.
    Of(Shape),
    /// The same with its middle away from the entity's own place. A bone begins at its joint and goes along Y, so a capsule
    /// around it has its middle at half its length.
    At { shape: Shape, center: Vec3 },
}

/// What a body weighs, in kilograms. Without one it is a kilogram for each cubic metre of its solid.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Mass(pub f32);

impl Default for Mass {
    fn default() -> Self {
        Self(1.0)
    }
}

/// How far a body can turn from its rest against the next body above it, in degrees about its own X, Y and Z. A bone goes
/// along Y: a knee turns about X alone, and Y is the twist of a shoulder. A `Ragdoll` above it keeps to it.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Joint {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for Joint {
    fn default() -> Self {
        Self {
            min: Vec3::splat(-180.0),
            max: Vec3::splat(180.0),
        }
    }
}

/// Solid to nobody, but it tells who comes and goes: its signals are "touched" and "parted". It has the forms that a `Solid`
/// has. Meshes count as their convex hull.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform)]
pub struct Trigger(pub Solid);

/// The camera's optics.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Lens {
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Nearest and farthest distance seen, in metres.
    pub near: f32,
    pub far: f32,
}

impl Default for Lens {
    fn default() -> Self {
        Self {
            fov: 45.0,
            near: 0.1,
            far: 1000.0,
        }
    }
}

impl From<&Lens> for Projection {
    fn from(lens: &Lens) -> Self {
        Self::Perspective(PerspectiveProjection {
            fov: lens.fov.to_radians(),
            near: lens.near,
            far: lens.far,
            near_clip_plane: vec4(0.0, 0.0, -1.0, -lens.near),
            ..default()
        })
    }
}

pub fn check_shape(shape: &mut Shape) -> Result<(), String> {
    let sizes = match *shape {
        Shape::Cuboid { size } => size,
        Shape::Sphere { radius } => Vec3::splat(radius),
        Shape::Capsule { radius, length } => vec3(radius, length, radius),
        Shape::Cylinder { radius, height } => vec3(radius, height, radius),
        Shape::Plane { size } => size.extend(1.0),
    };
    if sizes.min_element() > 0.0 {
        return Ok(());
    }
    Err("sizes must be above zero".into())
}

pub fn check_solid(solid: &mut Solid) -> Result<(), String> {
    match solid {
        Solid::AsSeen => Ok(()),
        Solid::Of(shape) | Solid::At { shape, .. } => check_shape(shape),
    }
}

pub fn check_mass(Mass(mass): &mut Mass) -> Result<(), String> {
    (*mass > 0.0)
        .then_some(())
        .ok_or("a mass is above zero".into())
}

pub fn check_joint(joint: &mut Joint) -> Result<(), String> {
    let (min, max) = (joint.min, joint.max);
    (min.cmple(max).all() && min.min_element() >= -180.0 && max.max_element() <= 180.0)
        .then_some(())
        .ok_or("a joint turns from min to max, between -180 and 180 degrees".into())
}

pub fn check_trigger(trigger: &mut Trigger) -> Result<(), String> {
    check_solid(&mut trigger.0)
}

/// Where the Transform of a record puts it.
pub fn translation(components: &Components) -> Option<Vec3> {
    let at = components.get("Transform")?["translation"].as_array()?;
    let along = |index: usize| Some(at.get(index)?.as_f64()? as f32);
    Some(vec3(along(0)?, along(1)?, along(2)?))
}

pub fn put_translation(components: &mut Components, place: Vec3) {
    if let Some(transform) = components.get_mut("Transform") {
        transform["translation"] = author::shorten(json!(place.to_array()));
    }
}

pub fn check_transform(transform: &mut Transform) -> Result<(), String> {
    if transform.rotation.is_normalized() {
        return Ok(());
    }
    // Fields are often set one by one, so any rotation but zero is taken for its direction.
    let direction = Vec4::from(transform.rotation)
        .try_normalize()
        .ok_or("a rotation can't be zero")?;
    transform.rotation = Quat::from_vec4(direction);
    Ok(())
}

pub fn check_lens(lens: &mut Lens) -> Result<(), String> {
    let right = lens.fov > 0.0 && lens.fov < 180.0 && lens.near > 0.0 && lens.far > lens.near;
    right
        .then_some(())
        .ok_or("fov must be between 0 and 180, near above 0 and far beyond near".into())
}

pub fn plugin(app: &mut App) {
    app.add_observer(|shape: On<Insert<Shape>>, mut commands: Commands| {
        let mut entity = commands.entity(shape.entity);
        entity.queue_silenced(show).queue_silenced(harden);
    })
    .add_observer(hide_shape)
    .add_observer(|surface: On<Insert<Surface>>, mut commands: Commands| {
        commands.entity(surface.entity).queue_silenced(paint);
    })
    .add_observer(|surface: On<Remove<Surface>>, mut commands: Commands| {
        commands.entity(surface.entity).queue_silenced(paint);
    })
    .add_observer(|solid: On<Insert<Solid>>, mut commands: Commands| {
        commands.entity(solid.entity).queue_silenced(harden);
    })
    .add_observer(|trigger: On<Insert<Trigger>>, mut commands: Commands| {
        commands.entity(trigger.entity).queue_silenced(harden);
    })
    // The body it is of says which form a mesh gets.
    .add_observer(|body: On<Insert<RigidBody>>, mut commands: Commands| {
        commands.entity(body.entity).queue_silenced(harden_meshes);
    })
    .add_observer(|body: On<Remove<RigidBody>>, mut commands: Commands| {
        commands.entity(body.entity).queue_silenced(harden_meshes);
    })
    .add_observer(
        |child: On<Insert<ChildOf>>, parts: Query<(), With<Part>>, mut commands: Commands| {
            if !parts.contains(child.entity) {
                commands.entity(child.entity).queue_silenced(harden_meshes);
            }
        },
    )
    .add_observer(|solid: On<Remove<Solid>>, mut commands: Commands| {
        commands.entity(solid.entity).queue_silenced(soften);
    })
    .add_observer(|trigger: On<Remove<Trigger>>, mut commands: Commands| {
        commands.entity(trigger.entity).queue_silenced(soften);
    })
    .add_observer(
        |insert: On<Insert<Mass>>, masses: Query<&Mass>, mut commands: Commands| {
            if let Ok(Mass(mass)) = masses.get(insert.entity) {
                (commands.entity(insert.entity)).try_insert(BodyMass(*mass));
            }
        },
    )
    .add_observer(|mass: On<Remove<Mass>>, mut commands: Commands| {
        commands.entity(mass.entity).try_remove::<BodyMass>();
    })
    .add_observer(
        |insert: On<Insert<Lens>>, lenses: Query<&Lens>, mut commands: Commands| {
            if let Ok(lens) = lenses.get(insert.entity) {
                commands
                    .entity(insert.entity)
                    .try_insert(Projection::from(lens));
            }
        },
    );
}

fn material(surface: Option<&Surface>) -> StandardMaterial {
    let surface = surface.cloned().unwrap_or_default();
    StandardMaterial {
        base_color: surface.base_color,
        metallic: surface.metallic,
        perceptual_roughness: surface.roughness,
        emissive: surface.emissive,
        ..default()
    }
}

fn mesh(shape: &Shape) -> Mesh {
    match *shape {
        Shape::Cuboid { size } => Cuboid::from_size(size).into(),
        Shape::Sphere { radius } => Sphere::new(radius).into(),
        Shape::Capsule { radius, length } => Capsule3d::new(radius, length).into(),
        Shape::Cylinder { radius, height } => Cylinder::new(radius, height).into(),
        Shape::Plane { size } => Plane3d::default().mesh().size(size.x, size.y).into(),
    }
}

/// One of few triangles, for far away.
pub fn simple(shape: &Shape) -> Simple {
    let mesh: Mesh = match *shape {
        Shape::Sphere { radius } => Sphere::new(radius).mesh().uv(12, 8),
        Shape::Capsule { radius, length } => (Capsule3d::new(radius, length).mesh())
            .longitudes(10)
            .latitudes(6)
            .into(),
        Shape::Cylinder { radius, height } => {
            Cylinder::new(radius, height).mesh().resolution(12).into()
        }
        _ => mesh(shape),
    };
    let read = |attribute: MeshVertexAttribute| {
        let values = mesh.attribute(attribute);
        let values = values.and_then(|values| values.as_float3());
        values.expect("Bevy's shapes have it").to_vec()
    };
    let places = read(Mesh::ATTRIBUTE_POSITION);
    let indices = mesh.indices().expect("Bevy's shapes have them").iter();
    Simple {
        normals: read(Mesh::ATTRIBUTE_NORMAL),
        colors: vec![[1.0; 3]; places.len()],
        indices: indices.map(|corner| corner as u32).collect(),
        error: 0.0,
        places,
    }
}

/// The mesh for a material with pictures. They lie on it in metres, upright and unturned, from the upper left corner of
/// each flat face. Around a round one a whole number of them goes, so that no seam is seen: `tile` metres are then a little
/// more or less.
pub fn unrolled(shape: &Shape, tile: f32) -> Mesh {
    let mut mesh = match *shape {
        // One made of equal triangles has no place where a picture could begin and end.
        Shape::Sphere { radius } => {
            // Bevy has its poles along Z.
            let upright = Quat::from_rotation_x(-FRAC_PI_2);
            Sphere::new(radius).mesh().uv(64, 32).rotated_by(upright)
        }
        _ => mesh(shape),
    };
    let around = |radius: f32| (TAU * radius / tile).round().max(1.0) * tile;
    let flat = |place: Vec3, normal: Vec3, half: Vec3| {
        let (right, down) = match normal.y {
            y if y > 0.5 => (Vec3::X, Vec3::Z),
            y if y < -0.5 => (Vec3::X, Vec3::NEG_Z),
            _ => (Vec3::Y.cross(normal), Vec3::NEG_Y),
        };
        let from_edge = |along: Vec3| place.dot(along) + half.dot(along.abs());
        vec2(from_edge(right), from_edge(down))
    };
    let on = |place: Vec3, normal: Vec3, made: Vec2| match *shape {
        Shape::Cuboid { size } => flat(place, normal, size / 2.0),
        Shape::Plane { size } => flat(place, normal, vec3(size.x, 0.0, size.y) / 2.0),
        Shape::Cylinder { radius, height } => match normal.y.abs() > 0.5 {
            true => flat(place, normal, vec3(radius, 0.0, radius)),
            false => vec2((1.0 - made.x) * around(radius), height / 2.0 - place.y),
        },
        Shape::Sphere { radius } => vec2(made.x * around(radius), made.y * PI * radius),
        Shape::Capsule { radius, length } => {
            let bow = normal.y.clamp(-1.0, 1.0).acos() * radius;
            let straight = (length / 2.0 - place.y).clamp(0.0, length);
            vec2((1.0 - made.x) * around(radius), bow + straight)
        }
    };
    let read = |attribute: MeshVertexAttribute| {
        let values = mesh
            .attribute(attribute)
            .and_then(|values| values.as_float3());
        values.expect("Bevy's shapes have it").to_vec()
    };
    let (places, normals) = (read(Mesh::ATTRIBUTE_POSITION), read(Mesh::ATTRIBUTE_NORMAL));
    let Some(VertexAttributeValues::Float32x2(made)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    else {
        unreachable!("Bevy's shapes have it");
    };
    for ((made, place), normal) in made.iter_mut().zip(places).zip(normals) {
        *made = on(place.into(), normal.into(), (*made).into()).into();
    }
    mesh
}

fn collider(shape: &Shape, center: Vec3) -> Collider {
    /// A plane has no inside to push a body out of, so it gets this much under it.
    const PLANE_DEPTH: f32 = 0.1;
    let (down, collider) = match *shape {
        Shape::Cuboid { size } => (0.0, Collider::cuboid(size.x, size.y, size.z)),
        Shape::Sphere { radius } => (0.0, Collider::sphere(radius)),
        Shape::Capsule { radius, length } => (0.0, Collider::capsule(radius, length)),
        Shape::Cylinder { radius, height } => (0.0, Collider::cylinder(radius, height)),
        Shape::Plane { size } => (
            PLANE_DEPTH / 2.0,
            Collider::cuboid(size.x, PLANE_DEPTH, size.y),
        ),
    };
    match center - Vec3::Y * down {
        Vec3::ZERO => collider,
        center => Collider::compound(vec![(center, Quat::IDENTITY, collider)]),
    }
}

/// What a `Solid` or a `Trigger` says of an entity.
fn felt(world: &World, entity: Entity) -> Option<&Solid> {
    let trigger = world.get::<Trigger>(entity).map(|trigger| &trigger.0);
    world.get::<Solid>(entity).or(trigger)
}

/// Works the collider out from what is `felt` and the Shape or, without a Shape, from the meshes.
pub fn form(world: &World, entity: Entity) -> Option<Collider> {
    let shape = match felt(world, entity)? {
        Solid::Of(shape) => Some((shape, Vec3::ZERO)),
        Solid::At { shape, center } => Some((shape, *center)),
        Solid::AsSeen => world.get::<Shape>(entity).map(|shape| (shape, Vec3::ZERO)),
    };
    match shape {
        Some((shape, center)) => Some(collider(shape, center)),
        None => terrain::collider(world, entity).or_else(|| of_meshes(world, entity)),
    }
}

/// Gives an entity the collider that it should have now.
pub fn harden(mut entity: EntityWorldMut) {
    let id = entity.id();
    let world = entity.world();
    if let Some(of) = scatter::above(world, id) {
        // Its copies are what is solid.
        entity.remove::<Collider>();
        entity.world_scope(|world| scatter::renew(world, of));
        return;
    }
    if felt(world, id).is_none() {
        return;
    }
    let mut collider = form(world, id);
    if let (Some(character), Some(stance)) = (entity.get::<Character>(), entity.get::<Stance>())
        && stance.crouching
    {
        collider = collider.map(|form| character::lower(&form, character.crouch_height));
    }
    match entity.contains::<Solid>() {
        true => entity.remove::<Sensor>(),
        false => entity.insert(Sensor),
    };
    match collider {
        Some(collider) => entity.insert(collider),
        None => entity.remove::<Collider>(),
    };
    // Avian takes the scale from the place that was last drawn, where rounding makes 1 into 0.9999999: a capsule is then a
    // hull of a few corners until the next tick, and another one with other frames.
    if !entity.contains::<ChildOf>()
        && let Some(scale) = entity.get::<Transform>().map(|place| place.scale)
        && let Some(mut collider) = entity.get_mut::<Collider>()
    {
        /// Avian's own, for what a scale makes into a hull.
        const CORNERS: u32 = 10;
        collider.set_scale(scale, CORNERS);
    }
}

/// For an entity that lost its Solid or its Trigger.
fn soften(mut entity: EntityWorldMut) {
    entity.remove::<(Collider, Sensor)>();
    harden(entity);
}

/// Anew for an entity and all below it that are as solid as their meshes.
fn harden_meshes(entity: EntityWorldMut) {
    let entity_id = entity.id();
    harden_below(entity.into_world_mut(), entity_id);
}

pub fn harden_below(world: &mut World, entity: Entity) {
    if world.get::<Scatter>(entity).is_some() {
        scatter::renew(world, entity);
        return;
    }
    let mut below = vec![entity];
    while let Some(entity) = below.pop() {
        below.extend(world.get::<Children>(entity).into_iter().flatten());
        if matches!(felt(world, entity), Some(Solid::AsSeen))
            && world.get::<Shape>(entity).is_none()
        {
            harden(world.entity_mut(entity));
        }
    }
}

/// The form of the meshes that an entity shows. Says why there is none, if it is a model or of one.
fn of_meshes(world: &World, entity: Entity) -> Option<Collider> {
    let is_node = (world.get::<Inner>(entity)).is_some_and(|inner| inner.node.is_some());
    if !is_node && world.get::<Model>(entity).is_none() || model::is_loading(world, entity) {
        return None;
    }
    let line = std::iter::successors(Some(entity), |entity| {
        world.get::<ChildOf>(*entity).map(ChildOf::parent)
    });
    let body = line
        .into_iter()
        .find_map(|entity| world.get::<RigidBody>(entity));
    let triangles = model::triangles(world, entity);
    // It is to be felt inside too, where triangles have nothing.
    let is_trigger = world.get::<Solid>(entity).is_none();
    let form = match body {
        _ if triangles.is_empty() => Err("it shows no mesh"),
        // Triangles have no inside: a body made of them would fall through others.
        body if is_trigger || body.is_some_and(|body| !body.is_static()) => {
            Collider::convex_hull(triangles.as_flattened())
                .ok_or("its mesh is flat, and a body that moves needs some thickness")
        }
        _ => {
            let corners = triangles.len() as u32 * 3;
            let indices = (0..corners).step_by(3).map(|at| [at, at + 1, at + 2]);
            // Else a body that slides over it stumbles at the edges between its triangles.
            let flags = TrimeshFlags::FIX_INTERNAL_EDGES;
            let corners = triangles.into_flattened();
            Collider::try_trimesh_with_config(corners, indices.collect(), flags)
                .map_err(|_| "its mesh has no whole triangle")
        }
    };
    form.map_err(|reason| {
        error!(
            "entity {} ({}) can't be solid as it is seen: {reason}; give its Solid a form, such as {{\"Of\": {{\"Cuboid\": {{\"size\": [1, 1, 1]}}}}}}",
            owner(world, entity).map_or(0, |id| id.0),
            world.get::<Name>(entity).map_or("nameless", Name::as_str),
        );
    })
    .ok()
}

/// Gives a Shape its mesh, and its material.
pub fn show(mut entity: EntityWorldMut) {
    let Some(shape) = entity.get::<Shape>().cloned() else {
        return;
    };
    let id = entity.id();
    let mesh = entity.world_scope(|world| {
        let mesh = match material::of_shape(world, id) {
            Some((_, look)) => {
                let mut mesh = unrolled(&shape, look.tile.x);
                material::lay_on(&look, &mut mesh);
                mesh
            }
            None => mesh(&shape),
        };
        world.resource_mut::<Assets<Mesh>>().add(mesh)
    });
    entity.insert(Mesh3d(mesh));
    paint(entity);
}

/// Gives a Shape the material of its `Material` or, without one, its `Surface`.
fn paint(mut entity: EntityWorldMut) {
    if !entity.contains::<Shape>() {
        return;
    }
    let id = entity.id();
    let plain = material(entity.get::<Surface>());
    let look = entity.world_scope(|world| match material::of_shape(world, id) {
        Some((look, _)) => look,
        None => world.resource_mut::<Assets<StandardMaterial>>().add(plain),
    });
    entity.insert(MeshMaterial3d(look));
}

fn hide_shape(shape: On<Remove<Shape>>, mut commands: Commands) {
    (commands.entity(shape.entity))
        .try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>()
        .queue_silenced(harden);
}
