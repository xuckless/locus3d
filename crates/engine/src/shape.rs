//! What people and agents say about an entity's look and body, and the Bevy and Avian components derived from it.

use avian3d::prelude::Collider;
use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::{WorldAssetRoot, WorldInstanceReady};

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
    /// The entity's own `Shape`.
    #[default]
    AsSeen,
    /// Another form than the one seen.
    Of(Shape),
}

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

/// A glTF file shown as a part of this entity, by its path in the project's `assets` directory, such as
/// "models/tree.glb". Its first scene, unless the path names another: "models/tree.glb#Scene1".
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Model(pub String);

/// The entity's model file is still being read.
#[derive(Component)]
pub struct Loading;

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
        Solid::Of(shape) => check_shape(shape),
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
    app.add_observer(show_shape)
        .add_observer(hide_shape)
        .add_observer(show_surface)
        .add_observer(hide_surface)
        .add_observer(|solid: On<Insert<Solid>>, mut commands: Commands| {
            commands.entity(solid.entity).queue_silenced(harden);
        })
        .add_observer(|solid: On<Remove<Solid>>, mut commands: Commands| {
            commands.entity(solid.entity).try_remove::<Collider>();
        })
        .add_observer(
            |insert: On<Insert<Lens>>, lenses: Query<&Lens>, mut commands: Commands| {
                if let Ok(lens) = lenses.get(insert.entity) {
                    commands
                        .entity(insert.entity)
                        .try_insert(Projection::from(lens));
                }
            },
        )
        .add_observer(show_model)
        .add_observer(|model: On<Remove<Model>>, mut commands: Commands| {
            commands
                .entity(model.entity)
                .try_remove::<(WorldAssetRoot, Loading)>();
        })
        .add_observer(|ready: On<WorldInstanceReady>, mut commands: Commands| {
            commands.entity(ready.entity).try_remove::<Loading>();
        })
        .add_systems(Update, give_up_loading);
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

fn collider(shape: &Shape) -> Collider {
    /// A plane has no inside to push a body out of, so it gets this much under it.
    const PLANE_DEPTH: f32 = 0.1;
    match *shape {
        Shape::Cuboid { size } => Collider::cuboid(size.x, size.y, size.z),
        Shape::Sphere { radius } => Collider::sphere(radius),
        Shape::Capsule { radius, length } => Collider::capsule(radius, length),
        Shape::Cylinder { radius, height } => Collider::cylinder(radius, height),
        Shape::Plane { size } => Collider::compound(vec![(
            Vec3::NEG_Y * PLANE_DEPTH / 2.0,
            Quat::IDENTITY,
            Collider::cuboid(size.x, PLANE_DEPTH, size.y),
        )]),
    }
}

/// Derives the collider from Solid and Shape.
fn harden(mut entity: EntityWorldMut) {
    let shape = match entity.get::<Solid>() {
        Some(Solid::Of(shape)) => Some(shape),
        Some(Solid::AsSeen) => entity.get::<Shape>(),
        None => return,
    };
    match shape.map(collider) {
        Some(collider) => entity.insert(collider),
        None => entity.remove::<Collider>(),
    };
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

fn show_model(
    model: On<Insert<Model>>,
    models: Query<&Model>,
    assets: Res<AssetServer>,
    mut commands: Commands,
) {
    let Ok(Model(path)) = models.get(model.entity) else {
        return;
    };
    let mut entity = commands.entity(model.entity);
    if path.is_empty() {
        entity.try_remove::<(WorldAssetRoot, Loading)>();
        return;
    }
    let scene = match path.contains('#') {
        true => assets.load(path),
        false => assets.load(GltfAssetLabel::Scene(0).from_asset(path.clone())),
    };
    entity.try_insert((WorldAssetRoot(scene), Loading));
}

/// A file that can't be read has been reported in the log; nothing is to wait for it.
fn give_up_loading(
    loading: Query<(Entity, &WorldAssetRoot), With<Loading>>,
    assets: Res<AssetServer>,
    mut commands: Commands,
) {
    for (entity, scene) in &loading {
        if assets.load_state(&scene.0).is_failed() {
            commands.entity(entity).try_remove::<Loading>();
        }
    }
}
