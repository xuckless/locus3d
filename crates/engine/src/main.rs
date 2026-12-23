//! Opens the engine window on a small lit scene. `--screenshot <file>` saves one picture and exits.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use locus_engine::{EnginePlugin, Shaders};

/// The frame in the picture: past the first few, which have no shadows or uploaded meshes yet.
const SHOT_FRAME: u32 = 10;

#[derive(Resource)]
struct Shot(PathBuf);

fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let shot = match (args.next().as_deref(), args.next()) {
        (None, _) => None,
        (Some("--screenshot"), Some(path)) => Some(Shot(path.into())),
        _ => {
            eprintln!("usage: locus-engine [--screenshot <file>]");
            return AppExit::from_code(2);
        }
    };
    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        shaders: match shot {
            Some(_) => Shaders::BeforeDrawing,
            None => Shaders::Background,
        },
    })
    .add_systems(Startup, scene);
    if let Some(shot) = shot {
        app.insert_resource(shot).add_systems(Update, shoot);
    }
    app.run()
}

fn scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(10.0, 10.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.3, 0.35, 0.4))),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::default())),
        MeshMaterial3d(materials.add(Color::srgb(1.0, 0.3, 0.1))),
        Transform::from_xyz(0.0, 0.5, 0.0),
    ));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, 8.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(-2.5, 3.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn shoot(shot: Res<Shot>, mut frame: Local<u32>, mut commands: Commands) {
    *frame += 1;
    if *frame == SHOT_FRAME {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(shot.0.clone()))
            .observe(
                |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                },
            );
    }
}
