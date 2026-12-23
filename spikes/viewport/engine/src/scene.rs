//! The scene and what input does to it: a drag orbits the camera, the wheel moves it closer, a click picks a cube.

use std::{
    f32::consts::{FRAC_PI_2, TAU},
    sync::{Arc, Mutex, mpsc::Receiver},
};

use bevy::{
    camera::RenderTarget,
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings},
    prelude::*,
    render::render_resource::{TextureFormat, TextureUsages},
};
use viewport_wire::{Input, Socket, ToEditor, ToEngine};

use crate::export::Viewport;

const CUBES: [(&str, Color); 6] = [
    ("Red cube", Color::srgb(0.9, 0.2, 0.15)),
    ("Orange cube", Color::srgb(0.95, 0.55, 0.1)),
    ("Yellow cube", Color::srgb(0.9, 0.85, 0.2)),
    ("Green cube", Color::srgb(0.2, 0.75, 0.3)),
    ("Blue cube", Color::srgb(0.2, 0.4, 0.95)),
    ("Violet cube", Color::srgb(0.6, 0.25, 0.85)),
];
const PICKED_GLOW: LinearRgba = LinearRgba::rgb(0.5, 0.5, 0.5);
/// A press that moves further than this, in pixels, is a drag.
const CLICK_SLOP: f32 = 4.;
const RADIANS_PER_PIXEL: f32 = 0.008;
const START_SIZE: (u32, u32) = (640, 360);

#[derive(Component)]
struct Cube;

/// What the left button is doing.
#[derive(Default)]
enum Pointer {
    #[default]
    Up,
    Pressed {
        at: Vec2,
    },
    Orbiting {
        last: Vec2,
    },
}

#[derive(Resource)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

#[derive(Resource)]
struct Editor {
    socket: Arc<Socket>,
    inbox: Mutex<Receiver<ToEngine>>,
}

pub fn plugin(socket: Arc<Socket>, inbox: Receiver<ToEngine>) -> impl Fn(&mut App) {
    let editor = Mutex::new(Some(Editor {
        socket,
        inbox: Mutex::new(inbox),
    }));
    move |app| {
        app.insert_resource(editor.lock().unwrap().take().expect("built once"))
            .insert_resource(ClearColor(Color::srgb(0.12, 0.16, 0.24)))
            .insert_resource(Orbit {
                yaw: 0.6,
                pitch: 0.5,
                distance: 9.,
            })
            .add_systems(Startup, spawn)
            .add_systems(Update, (take_input, orbit, spin).chain());
    }
}

/// A picture for the camera to draw into, which the exporter copies from.
fn target((width, height): (u32, u32)) -> Image {
    let mut image = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    // Every frame overwrites all of it.
    image.data = None;
    image.copy_on_resize = false;
    image
}

fn spawn(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let image = images.add(target(START_SIZE));
    commands.spawn((
        Camera3d::default(),
        RenderTarget::Image(image.clone().into()),
        Transform::default(),
    ));
    commands.insert_resource(Viewport {
        image,
        input_seq: 0,
    });
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4., 8., 3.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(14., 14.))),
        MeshMaterial3d(materials.add(Color::srgb(0.35, 0.38, 0.42))),
    ));
    let cube = meshes.add(Cuboid::default());
    for (index, (name, color)) in CUBES.into_iter().enumerate() {
        let around = Quat::from_rotation_y(TAU * index as f32 / CUBES.len() as f32);
        commands.spawn((
            Cube,
            Name::new(name),
            Mesh3d(cube.clone()),
            MeshMaterial3d(materials.add(color)),
            Transform::from_translation(around * Vec3::new(3., 1., 0.)),
        ));
    }
}

fn spin(time: Res<Time>, mut cubes: Query<&mut Transform, With<Cube>>) {
    for mut cube in &mut cubes {
        cube.rotate_y(0.8 * time.delta_secs());
        cube.rotate_local_x(0.5 * time.delta_secs());
    }
}

fn orbit(orbit: Res<Orbit>, mut camera: Single<&mut Transform, With<Camera3d>>) {
    let turn = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.);
    **camera = Transform::from_translation(turn * Vec3::Z * orbit.distance)
        .looking_at(Vec3::Y * 0.5, Vec3::Y);
}

#[expect(
    clippy::too_many_arguments,
    reason = "a Bevy system names what it touches"
)]
fn take_input(
    mut editor: ResMut<Editor>,
    mut pointer: Local<Pointer>,
    mut orbit: ResMut<Orbit>,
    mut viewport: ResMut<Viewport>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    cubes: Query<(Entity, &Name, &MeshMaterial3d<StandardMaterial>), With<Cube>>,
    mut rays: MeshRayCast,
    mut exit: MessageWriter<AppExit>,
) {
    let Editor { socket, inbox } = &mut *editor;
    for message in inbox.get_mut().unwrap().try_iter() {
        let (seq, input) = match message {
            ToEngine::Input { seq, input } => (seq, input),
            ToEngine::Quit => {
                exit.write(AppExit::Success);
                continue;
            }
            // The reader thread sends these straight to the exporter.
            ToEngine::Release { .. } => continue,
        };
        viewport.input_seq = seq;
        match input {
            Input::Resize { width, height } => {
                if let Some(mut image) = images.get_mut(&viewport.image) {
                    *image = target((width, height));
                }
            }
            Input::Wheel { lines } => {
                orbit.distance = (orbit.distance * 0.9_f32.powf(lines)).clamp(3., 30.);
            }
            Input::PointerMove { x, y } => {
                let now = Vec2::new(x, y);
                let from = match *pointer {
                    Pointer::Pressed { at } if at.distance(now) > CLICK_SLOP => at,
                    Pointer::Orbiting { last } => last,
                    Pointer::Up | Pointer::Pressed { .. } => continue,
                };
                let turned = (now - from) * RADIANS_PER_PIXEL;
                orbit.yaw -= turned.x;
                orbit.pitch = (orbit.pitch + turned.y).clamp(0.05, FRAC_PI_2 - 0.05);
                *pointer = Pointer::Orbiting { last: now };
            }
            Input::PointerButton {
                x,
                y,
                pressed: true,
            } => {
                *pointer = Pointer::Pressed {
                    at: Vec2::new(x, y),
                }
            }
            Input::PointerButton { pressed: false, .. } => {
                let Pointer::Pressed { at } = std::mem::take(&mut *pointer) else {
                    continue;
                };
                let (camera, place) = *camera;
                let Ok(ray) = camera.viewport_to_world(place, at) else {
                    continue;
                };
                let hit = rays
                    .cast_ray(ray, &MeshRayCastSettings::default())
                    .first()
                    .map(|(entity, _)| *entity);
                let mut picked = None;
                for (entity, name, material) in &cubes {
                    let is_hit = hit == Some(entity);
                    if let Some(mut material) = materials.get_mut(material) {
                        material.emissive = if is_hit {
                            PICKED_GLOW
                        } else {
                            LinearRgba::BLACK
                        };
                    }
                    if is_hit {
                        picked = Some(name.to_string());
                    }
                }
                if let Err(error) = socket.send(&ToEditor::Picked { cube: picked }, &[]) {
                    warn!("the editor did not hear of a pick: {error}");
                }
            }
        }
    }
}
