//! What people and agents say about an entity's look and body, and the Bevy and Avian components derived from it.

use avian3d::prelude::{Collider, Mass as BodyMass, RigidBody, Sensor, TrimeshFlags};
use bevy::prelude::*;

use crate::character::{self, Character, Stance};
use crate::ids::owner;
use crate::instance::Inner;
use crate::model::{self, Model, Part};
use crate::terrain;
use crate::terrain::scatter::{self, Scatter};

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

/// The material of a `Shape`.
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
/// along Y: a knee turns about X alone, and Y is the twist of a shoulder. It is what a ragdoll will be made from; until
/// there is one, nothing turns by it.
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
    app.add_observer(show_shape)
        .add_observer(hide_shape)
        .add_observer(show_surface)
        .add_observer(hide_surface)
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

fn show_shape(
    shape: On<Insert<Shape>>,
    shapes: Query<(&Shape, Option<&Surface>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if let Ok((form, surface)) = shapes.get(shape.entity) {
        (commands.entity(shape.entity))
            .try_insert((
                Mesh3d(meshes.add(mesh(form))),
                MeshMaterial3d(materials.add(material(surface))),
            ))
            .queue_silenced(harden);
    }
}

fn hide_shape(shape: On<Remove<Shape>>, mut commands: Commands) {
    (commands.entity(shape.entity))
        .try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>()
        .queue_silenced(harden);
}

fn show_surface(
    surface: On<Insert<Surface>>,
    surfaces: Query<&Surface, With<Shape>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if let Ok(look) = surfaces.get(surface.entity) {
        let material = materials.add(material(Some(look)));
        commands
            .entity(surface.entity)
            .try_insert(MeshMaterial3d(material));
    }
}

fn hide_surface(
    surface: On<Remove<Surface>>,
    shapes: Query<(), With<Shape>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if shapes.contains(surface.entity) {
        let material = materials.add(material(None));
        commands
            .entity(surface.entity)
            .try_insert(MeshMaterial3d(material));
    }
}
