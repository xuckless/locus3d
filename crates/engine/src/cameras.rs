//! Which camera is seen where. The scene's cameras are the game's; the `Eye` is the engine's own, for looking around while
//! editing. One of them at a time draws the view.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ShadowLodOrigin};
use bevy::gizmos::transform_gizmo::TransformGizmoCamera;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use locus_protocol::{CommandError, Id, Mode};

use crate::bones::Found;
use crate::ids::{Ids, SceneId};
use crate::mode::Game;
use crate::shape::Lens;
use crate::{Screen, shots};

/// The editing person's camera. It is in no scene and no command sees it.
#[derive(Component)]
pub struct Eye;

/// What only the Eye sees, and in the editor the game's camera: help for the person who edits, which is in no picture.
pub const HELP: RenderLayers = RenderLayers::layer(14);

/// A camera that takes a picture for a command, into an image of its own.
#[derive(Component)]
pub struct Shutter;

/// What a `Shutter` with `Alone` sees.
pub const ALONE: RenderLayers = RenderLayers::layer(13);

/// On a camera that is to have one figure in its picture and nothing around it, neither sky nor haze.
#[derive(Component)]
pub struct Alone;

/// Tells Bevy which camera counts, for the gizmo and for what shadows are worth drawing.
type Shown = (TransformGizmoCamera, ShadowLodOrigin);

/// Where the view is drawn to.
#[derive(Resource, Clone)]
pub struct Canvas(pub RenderTarget);

pub fn plugin(app: &mut App) {
    app.add_observer(aim)
        .add_systems(Startup, |mut commands: Commands| {
            let lens = Lens::default();
            commands.spawn((
                Eye,
                RenderLayers::default().union(&HELP),
                Camera3d::default(),
                Projection::from(&lens),
                START,
                Shown::default(),
            ));
        })
        .add_systems(PostUpdate, choose.before(TransformSystems::Propagate));
}

/// Where the Eye is without a camera in the scene to start from.
const START: Transform = Transform::from_xyz(0.0, 3.0, 8.0);

/// New cameras wait for `choose`, else every one of them would draw at once.
fn aim(
    added: On<Add<Camera>>,
    canvas: Res<Canvas>,
    mut cameras: Query<&mut Camera, Without<Shutter>>,
    mut commands: Commands,
) {
    if let Ok(mut camera) = cameras.get_mut(added.entity) {
        camera.is_active = false;
        commands.entity(added.entity).try_insert(canvas.0.clone());
    }
}

/// A camera of the scene by its id.
pub fn of(world: &World, id: Id) -> Result<Entity, CommandError> {
    let entity = world.resource::<Ids>().get(id);
    let entity = entity.ok_or(CommandError::NoEntity(id))?.whole();
    let entity = entity.filter(|entity| world.get::<Camera3d>(*entity).is_some());
    entity.ok_or_else(|| CommandError::NoComponent("Camera3d".into()))
}

/// The scene's camera: the one that its shots show, else the one with the lowest id that is not hidden.
pub fn scene_camera(world: &mut World) -> Option<Entity> {
    if let Some(shown) = shots::shown(world) {
        return Some(shown);
    }
    let mut cameras = world.query_filtered::<(Entity, &SceneId), With<Camera3d>>();
    (cameras.iter(world))
        .filter(|(entity, _)| is_visible(world, *entity))
        .min_by_key(|(_, id)| id.0)
        .map(|(entity, _)| entity)
}

/// As it says itself and those above it: Bevy's own answer comes late in each frame, and a game that just began has none.
pub fn is_visible(world: &World, entity: Entity) -> bool {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let mut said = std::iter::successors(Some(entity), above)
        .filter_map(|entity| world.get::<Visibility>(entity))
        .filter(|visible| **visible != Visibility::Inherited);
    said.next() != Some(&Visibility::Hidden)
}

/// The Eye, if the view is what it sees.
pub fn eye_in_use(world: &mut World) -> Option<Entity> {
    let editing = world.resource::<Game>().mode() == Mode::Edit;
    let looks_around = match *world.resource::<Screen>() {
        Screen::Window | Screen::Editor => editing,
        // Nobody is there to look around.
        Screen::Headless | Screen::NoGpu => return None,
    };
    if !looks_around && scene_camera(world).is_some() {
        return None;
    }
    world
        .query_filtered::<Entity, With<Eye>>()
        .single(world)
        .ok()
}

/// Whether the view shows what is on the layer `HELP`.
pub fn shows_help(world: &mut World) -> bool {
    *world.resource::<Screen>() == Screen::Editor || eye_in_use(world).is_some()
}

/// Lets the right camera draw the view, and no other.
pub fn choose(world: &mut World) {
    let shown = match *world.resource::<Screen>() {
        // Only commands ask for pictures, and those have a camera of their own.
        Screen::Headless | Screen::NoGpu => None,
        Screen::Window | Screen::Editor => eye_in_use(world).or_else(|| scene_camera(world)),
    };
    let mut cameras =
        world.query_filtered::<(Entity, &mut Camera), (Without<Shutter>, With<Camera3d>)>();
    let mut switched = Vec::new();
    for (entity, mut camera) in cameras.iter_mut(world) {
        // Over the view's camera, the gizmo's overlay.
        let active = Some(entity) == shown || (camera.order > 0 && shown.is_some());
        if camera.is_active != active {
            camera.is_active = active;
            switched.push(entity);
        }
    }
    let is_editor = *world.resource::<Screen>() == Screen::Editor;
    for entity in switched {
        if is_editor && Some(entity) == shown {
            (world.entity_mut(entity)).insert(RenderLayers::default().union(&HELP));
        }
        match Some(entity) == shown {
            true => world.entity_mut(entity).insert(Shown::default()),
            false => world.entity_mut(entity).remove::<Shown>(),
        };
    }
}

/// The view's size in pixels.
pub fn view_size(world: &mut World) -> Vec2 {
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let window = windows
        .single(world)
        .expect("there is always a window, if only in name");
    window.physical_size().as_vec2().max(Vec2::ONE)
}

/// Puts the Eye where the scene's camera is, for a scene just opened.
pub fn start_from_scene_camera(world: &mut World) {
    shots::forget(world);
    let camera = scene_camera_place(world);
    let mut eyes = world.query_filtered::<&mut Transform, With<Eye>>();
    if let Ok(mut eye) = eyes.single_mut(world) {
        *eye = camera.unwrap_or(START.looking_at(Vec3::ZERO, Vec3::Y));
    }
}

/// From the Transforms, as a scene just opened has no places worked out yet.
fn scene_camera_place(world: &mut World) -> Option<Transform> {
    let entity = scene_camera(world)?;
    Some(place(world, entity).compute_transform())
}

/// The Transform by which an entity is at a place in the world, whatever it is a child of. Its scale stays, which would else
/// drift by what each time rounds.
pub fn local(world: &World, entity: Entity, to: Transform) -> Transform {
    let parent = world.get::<ChildOf>(entity).map(ChildOf::parent);
    let to = match parent {
        Some(parent) => GlobalTransform::from(to).reparented_to(&place(world, parent)),
        None => to,
    };
    let now = world.get::<Transform>(entity);
    to.with_scale(now.map_or(Vec3::ONE, |now| now.scale))
}

pub fn put(world: &mut World, entity: Entity, to: Transform) {
    let to = local(world, entity, to);
    if let Some(mut now) = world.get_mut::<Transform>(entity) {
        now.set_if_neq(to);
    }
}

/// Where an entity is in the world, by the Transforms as they are now. Bevy works its own answer out late in each frame.
pub fn place(world: &World, entity: impl Into<Found>) -> GlobalTransform {
    place_below(world, entity, None)
}

/// Where an entity is, as one that it is below sees it.
pub fn place_below(
    world: &World,
    entity: impl Into<Found>,
    top: Option<Entity>,
) -> GlobalTransform {
    let mut place = GlobalTransform::IDENTITY;
    let mut above = Some(entity.into());
    while let Some(entity) = above.filter(|above| Some(*above) != top.map(Found::There)) {
        if let Some(transform) = entity.transform(world) {
            place = transform * place;
        }
        above = entity.above(world);
    }
    place
}
